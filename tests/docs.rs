//! Checks that the code in `docs/api-requests.md` is still the code it links to.

#![allow(clippy::unwrap_used)]

use std::{fs, path::Path};

/// Without indentation, as a listing has less of it.
fn lines(text: &str) -> String {
    let lines = text.trim().lines().map(|line| format!("{}\n", line.trim()));
    lines.collect()
}

#[test]
fn each_listing_is_in_the_file_it_links_to() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    let text = fs::read_to_string(docs.join("api-requests.md")).unwrap();
    let mut count = 0;
    // Text, then a listing, then text.
    let parts: Vec<_> = text.split("```").collect();
    for [before, listing] in parts.as_chunks().0 {
        let before = before.trim_end().lines().last().unwrap_or_default();
        let Some((_, link)) = before.split_once("](../") else {
            continue; // The call that is missing.
        };
        let file = link.split(')').next().unwrap();
        let code = fs::read_to_string(docs.join("..").join(file)).unwrap();
        let listing = listing.strip_prefix("rust").unwrap();
        assert!(
            format!("\n{}", lines(&code)).contains(&format!("\n{}", lines(listing))),
            "copy it again from {file} to docs/api-requests.md:\n{listing}"
        );
        count += 1;
    }
    assert!(count > 0);
    assert_eq!(
        count,
        text.matches("](../").count(),
        "a link without a listing"
    );
}
