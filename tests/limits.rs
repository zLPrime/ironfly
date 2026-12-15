//! Texts just inside and just outside the limits in `docs/spec.md` that are too large for `tests/corpus`.

fn category(json: &str) -> &'static str {
    match ironfly::parse(json) {
        Ok(_) => "ok",
        Err(errors) => {
            assert_eq!(errors.len(), 1);
            errors.first().map_or("", |e| e.category)
        }
    }
}

#[test]
fn size() {
    let patient = r#"{"resourceType": "Patient"}"#;
    let filled = |bytes: usize| format!("{patient}{}", " ".repeat(bytes - patient.len()));
    assert_eq!(category(&filled(100_000_000)), "ok");
    assert_eq!(category(&filled(100_000_001)), "TOO_LARGE");
}

/// `[0,0,0]` has four values. It isn't a resource, but is much faster to check than one with as many.
#[test]
fn values() {
    let array = |values: usize| format!("[{}]", vec!["0"; values - 1].join(","));
    assert_eq!(category(&array(3_000_000)), "MISSING_RESOURCE_TYPE");
    assert_eq!(category(&array(3_000_001)), "TOO_LARGE");
}
