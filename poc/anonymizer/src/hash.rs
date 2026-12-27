//! Hashes text, so that equal texts stay equal but nobody can read them.

use ironfly::Resource;
use sha2::{Digest, Sha256};

/// `Patient/23` becomes `Patient/c846…`, so it still leads to the Patient whose `id` was hashed.
/// `poc/anonymizer/README.md` lists the other forms.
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
    let has_only = |text: &str, others: &str| {
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || others.contains(c);
        text.chars().all(is_allowed)
    };
    let is_id = |id: &str| (1..=64).contains(&id.len()) && has_only(id, "-.");
    let is_type = |name: &str| Resource::new(name).is_ok();

    let (current, end) = text.split_at_checked(text.find("/_history/").unwrap_or(text.len()))?;
    let (start, id) = current.split_at_checked(current.rfind('/')? + 1)?;
    let (base, type_name) =
        start.split_at_checked(start.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1))?;
    let is_base = base.is_empty() || base.starts_with("http://") || base.starts_with("https://");
    let is_split = is_id(id)
        && end.strip_prefix("/_history/").is_none_or(is_id)
        && is_type(type_name.strip_suffix('/')?)
        && is_base
        && has_only(base, "/.:%$")
        // The id after another type would stay readable.
        && !base.split('/').any(is_type);
    is_split.then_some((start, id, end))
}

/// HMAC-SHA256 in lowercase hex: <https://www.rfc-editor.org/rfc/rfc2104#section-2>
pub fn hmac(key: &[u8], text: &[u8]) -> String {
    let mut block = [0; 64];
    let hashed = Sha256::digest(key);
    let key = match key.len() > block.len() {
        true => &hashed,
        false => key,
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

#[test]
fn hmac_gives_the_values_of_rfc_4231() {
    // https://www.rfc-editor.org/rfc/rfc4231#section-4: cases 2, 3 and 6, whose key is longer than a block.
    let cases: [(&[u8], &[u8], &str); 3] = [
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
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
    ];
    for (key, text, expected) in cases {
        assert_eq!(hmac(key, text), expected);
    }
}
