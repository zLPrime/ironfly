//! Lays out JSON one value per line, and marks what another JSON doesn't have.

use crate::json::{self, Json, Kind};

#[derive(Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub differs: bool,
}

pub struct Comparison {
    pub ours: Vec<Line>,
    pub theirs: Vec<Line>,
    /// A missing or extra element counts once, whatever is in it.
    pub differences: usize,
}

/// Ignores the order of properties: theirs are shown in the order of ours. Number text counts, as in `75.50`.
pub fn compare(ours: &str, theirs: &str) -> Result<Comparison, String> {
    // Some tools start their files with a byte order mark.
    let theirs = theirs.trim_start_matches('\u{feff}');
    let read = |text| json::read(text).map_err(|e| format!("not JSON: {}", e.message));
    let (a, b) = (read(ours)?, read(theirs)?);
    let mut layout = Layout::default();
    layout.value(&a, Some(&b), "", "");
    let ours = std::mem::take(&mut layout.lines);
    // Two values that differ are one difference, not two.
    let differences = layout.missing + layout.unequal;
    layout.missing = 0;
    layout.reorders = true;
    layout.value(&b, Some(&a), "", "");
    Ok(Comparison {
        ours,
        theirs: layout.lines,
        differences: differences + layout.missing,
    })
}

#[derive(Default)]
struct Layout {
    lines: Vec<Line>,
    depth: usize,
    /// Puts properties in the order of `other`.
    reorders: bool,
    /// In `other`.
    missing: usize,
    unequal: usize,
}

impl Layout {
    /// `start` is such as `"name": `, and `end` a comma or nothing.
    fn value(&mut self, json: &Json, other: Option<&Json>, start: &str, end: &str) {
        match (&json.kind, other.map(|o| &o.kind)) {
            (Kind::Object(fields), Some(Kind::Object(others))) => {
                let place = |name: &str| others.iter().position(|(n, _)| n == name);
                let mut fields: Vec<_> = fields.iter().collect();
                if self.reorders {
                    fields.sort_by_key(|(name, _)| place(name).unwrap_or(usize::MAX));
                }
                self.object(&fields, Some(others), start, end);
            }
            (Kind::Object(fields), _) => {
                self.note(other);
                self.object(&fields.iter().collect::<Vec<_>>(), None, start, end);
            }
            (Kind::Array(items), others) => {
                let others = match others {
                    Some(Kind::Array(others)) => Some(others),
                    _ => {
                        self.note(other);
                        None
                    }
                };
                self.line(format!("{start}["), others.is_none());
                self.depth += 1;
                for (i, item) in items.iter().enumerate() {
                    let other = others.and_then(|o| o.get(i));
                    if others.is_some() && other.is_none() {
                        self.missing += 1;
                    }
                    self.value(item, other, "", comma(i, items.len()));
                }
                self.depth -= 1;
                self.line(format!("]{end}"), others.is_none());
            }
            (kind, others) => {
                let is_same = match (kind, others) {
                    (Kind::String(a), Some(Kind::String(b))) => a == b,
                    _ => other.is_some_and(|o| o.text == json.text),
                };
                if !is_same {
                    self.note(other);
                }
                self.line(format!("{start}{}{end}", json.text), !is_same);
            }
        }
    }

    fn object(
        &mut self,
        fields: &[&(String, Json)],
        others: Option<&Vec<(String, Json)>>,
        start: &str,
        end: &str,
    ) {
        self.line(format!("{start}{{"), others.is_none());
        self.depth += 1;
        for (i, (name, value)) in fields.iter().enumerate() {
            let other = others.and_then(|o| o.iter().find(|(n, _)| n == name));
            let other = other.map(|(_, value)| value);
            if others.is_some() && other.is_none() {
                self.missing += 1;
            }
            let start = format!("{}: ", serde_json::Value::from(name.as_str()));
            self.value(value, other, &start, comma(i, fields.len()));
        }
        self.depth -= 1;
        self.line(format!("}}{end}"), others.is_none());
    }

    /// Without another value, a missing element around it is counted already.
    fn note(&mut self, other: Option<&Json>) {
        self.unequal += usize::from(other.is_some());
    }

    fn line(&mut self, text: String, differs: bool) {
        let text = format!("{}{text}", "  ".repeat(self.depth));
        self.lines.push(Line { text, differs });
    }
}

fn comma(index: usize, count: usize) -> &'static str {
    if index + 1 < count { "," } else { "" }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Each line, with `!` before those that differ.
    fn show(lines: &[Line]) -> String {
        let line = |l: &Line| format!("{}{}\n", if l.differs { "!" } else { " " }, l.text);
        lines.iter().map(line).collect()
    }

    fn differences(a: &str, b: &str) -> usize {
        let count = compare(a, b).unwrap().differences;
        assert_eq!(compare(b, a).unwrap().differences, count);
        count
    }

    #[test]
    fn marks_what_the_other_does_not_have() {
        let ours = r#"{"id":"1","name":[{"family":"A"},{"text":"B"}],"active":true}"#;
        let theirs = r#"{"active":true,"name":[{"use":"usual","family":"C"}],"id":"1"}"#;
        let comparison = compare(ours, theirs).unwrap();
        assert_eq!(
            show(&comparison.ours),
            r#" {
   "id": "1",
   "name": [
     {
!      "family": "A"
     },
!    {
!      "text": "B"
!    }
   ],
   "active": true
 }
"#
        );
        assert_eq!(
            show(&comparison.theirs),
            r#" {
   "id": "1",
   "name": [
     {
!      "family": "C",
!      "use": "usual"
     }
   ],
   "active": true
 }
"#
        );
        assert_eq!(comparison.differences, 3);
    }

    #[test]
    fn counts_each_difference_once() {
        assert_eq!(
            differences(r#"{"a":1,"b":["x"]}"#, r#"{"b":["\u0078"],"a":1}"#),
            0
        );
        assert_eq!(differences(r#"{"a":75.50}"#, r#"{"a":75.5}"#), 1);
        assert_eq!(differences(r#"{"a":[1,2]}"#, r#"{"a":[2,1]}"#), 2);
        assert_eq!(differences(r#"{"a":{"b":[1,2]}}"#, r#"{}"#), 1);
        assert_eq!(differences(r#"{"a":{"b":[1,2]}}"#, r#"{"a":[1]}"#), 1);
        assert_eq!(differences(r#"{"a":{"b":[1,2]}}"#, r#"{"a":{"b":1}}"#), 1);
        assert_eq!(differences(r#"{"a":1}"#, r#"{"b":1}"#), 2);
    }

    #[test]
    fn accepts_a_byte_order_mark_and_nothing_else_around_json() {
        assert_eq!(compare("{}", "\u{feff}{}").unwrap().differences, 0);
        assert!(compare("{}", "Finished!").is_err());
    }
}
