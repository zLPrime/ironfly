//! Hashes text, so that equal texts stay equal but nobody can read them.

use ironfly::Resource;
use sha2::{Digest, Sha256};

/// `Patient/23` becomes `Patient/c846…`, so it still leads to the Patient whose `id` was hashed.
/// `docs/spec.md` lists the other forms.
pub fn reference(text: &str, key: &str) -> String {
    let hash = |text: &str| hmac(key.as_bytes(), text.as_bytes());
    // The resource around it, which has no id here.
    if text == "#" {
        return text.into();
    }
    for start in ["#", "urn:uuid:", "urn:oid:"] {
        if let Some(id) = text.strip_prefix(start) {
            return format!("{start}{}", hash(id));
        }
    }
    match split(text) {
        Some((start, id, end)) => format!("{start}{}{end}", hash(id)),
        None => hash(text),
    }
}

/// `http://x.org/Patient/23/_history/2` as `http://x.org/Patient/`, `23` and `/_history/2`:
/// <https://hl7.org/fhir/R4/references.html#literal>
fn split(text: &str) -> Option<(&str, &str, &str)> {
    let is_id = |id: &str| {
        (1..=64).contains(&id.len())
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-.".contains(c))
    };
    let is_type = |name: &str| Resource::new(name).is_ok();
    let (current, end) = match text.split_once("/_history/") {
        Some((current, version)) if is_id(version) => (current, text.strip_prefix(current)?),
        Some(_) => return None,
        None => (text, ""),
    };
    let (start, id) = current.rsplit_once('/')?;
    let type_name = start.rsplit('/').next()?;
    let base = start.strip_suffix(type_name)?;
    let is_base = base.is_empty()
        || ["http://", "https://"].iter().any(|scheme| {
            base.strip_prefix(scheme).is_some_and(|rest| {
                rest.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/.:%$".contains(c))
                    // The id after another type would stay readable.
                    && !rest.split('/').any(is_type)
            })
        });
    let start = current.strip_suffix(id)?;
    (is_id(id) && is_base && is_type(type_name)).then_some((start, id, end))
}

/// HMAC-SHA256 in lowercase hex: <https://www.rfc-editor.org/rfc/rfc2104#section-2>
pub fn hmac(key: &[u8], text: &[u8]) -> String {
    let mut block = [0; 64];
    let hashed = Sha256::digest(key);
    let key = if key.len() > block.len() {
        &hashed
    } else {
        key
    };
    block.iter_mut().zip(key).for_each(|(b, k)| *b = *k);
    let inner = Sha256::new()
        .chain_update(block.map(|b| b ^ 0x36))
        .chain_update(text)
        .finalize();
    let outer = Sha256::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize();
    outer.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <https://www.rfc-editor.org/rfc/rfc4231#section-4>
    #[test]
    fn hmac_gives_the_values_of_rfc_4231() {
        let counted: Vec<u8> = (1..=25).collect();
        let cases: [(&[u8], &[u8], &str); 7] = [
            (
                &[0x0b; 20],
                b"Hi There",
                "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            ),
            (
                b"Jefe",
                b"what do ya want for nothing?",
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            ),
            (
                &[0xaa; 20],
                &[0xdd; 50],
                "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
            ),
            (
                &counted,
                &[0xcd; 50],
                "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
            ),
            // The RFC only prints the start of this one.
            (
                &[0x0c; 20],
                b"Test With Truncation",
                "a3b6167473100ee06e0c796c2955552b",
            ),
            // Longer than a block, so the key is hashed first.
            (
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First",
                "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
            ),
            (
                &[0xaa; 131],
                b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.",
                "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
            ),
        ];
        for (key, text, expected) in cases {
            let got = hmac(key, text);
            assert_eq!(got.len(), 64);
            assert!(got.starts_with(expected), "{got} isn't {expected}");
        }
    }
}
