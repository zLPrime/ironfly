//! Texts just inside and just outside the limits in `docs/spec.md` that are too large for `tests/corpus`.

use ironfly::Category;

/// `None` if it parses.
fn category(json: &str) -> Option<Category> {
    let errors = ironfly::parse(json).err()?;
    assert_eq!(errors.len(), 1);
    Some(errors.first()?.category)
}

#[test]
fn size() {
    let patient = r#"{"resourceType": "Patient"}"#;
    let filled = |bytes: usize| format!("{patient}{}", " ".repeat(bytes - patient.len()));
    assert_eq!(category(&filled(100_000_000)), None);
    assert_eq!(category(&filled(100_000_001)), Some(Category::TooLarge));
}

/// `[0,0,0]` has four values. It isn't a resource, but is much faster to check than one with as many.
#[test]
fn values() {
    let array = |values: usize| format!("[{}]", vec!["0"; values - 1].join(","));
    assert_eq!(category(&array(3_000_000)), Some(Category::InvalidType));
    assert_eq!(category(&array(3_000_001)), Some(Category::TooLarge));
}
