//! Reads a narrative's XHTML: <https://hl7.org/fhir/R4/narrative.html#xhtml>.

const ELEMENTS: &str = " a abbr acronym b big blockquote br caption cite code col colgroup dd dfn div dl dt em h1 h2 h3 h4 h5 h6 \
    hr i img li ol p pre q samp small span strong sub sup table tbody td tfoot th thead tr tt ul var ";
/// Of any element, then of some.
const ATTRIBUTES: &str = " title style class id lang xml:lang dir accesskey tabindex ";
const OWN: [(&str, &str); 8] = [
    (
        "a",
        " href name charset type hreflang rel rev shape coords ",
    ),
    ("img", " src alt longdesc height width usemap ismap "),
    (
        "table",
        " summary width border frame rules cellspacing cellpadding ",
    ),
    (
        "td",
        " abbr axis headers scope rowspan colspan align valign char charoff bgcolor width height nowrap ",
    ),
    (
        "th",
        " abbr axis headers scope rowspan colspan align valign char charoff bgcolor width height nowrap ",
    ),
    ("tr", " align valign char charoff bgcolor "),
    ("col", " span width align valign char charoff "),
    ("colgroup", " span width align valign char charoff "),
];
const NAMESPACE: &str = "http://www.w3.org/1999/xhtml";

/// Whether it is one `div` in well-formed XML, with only the elements and attributes R4 allows.
pub fn is_allowed(xhtml: &str) -> bool {
    read(xhtml).is_some()
}

/// Whether there is text or an image. Also if it can't be read, as that is reported already.
pub fn has_content(xhtml: &str) -> bool {
    read(xhtml).unwrap_or(true)
}

/// Whether it has content. `None` if it isn't allowed.
fn read(xhtml: &str) -> Option<bool> {
    let mut rest = xhtml.trim();
    let mut open: Vec<&str> = Vec::new();
    let mut has_content = false;
    // Starts with the `div`.
    rest.strip_prefix("<div")
        .filter(|r| r.starts_with([' ', '\n', '\r', '\t', '>', '/']))?;
    loop {
        if let Some(comment) = rest.strip_prefix("<!--") {
            let (_, after) = comment.split_once("--")?;
            rest = after.strip_prefix('>')?;
        } else if let Some(end) = rest.strip_prefix("</") {
            let (name, after) = end.split_once('>')?;
            if open.pop()? != name.trim_end() {
                return None;
            }
            rest = after;
        } else {
            let (tag, after) = start(rest.strip_prefix('<')?)?;
            has_content |= tag.name == "img";
            if open.is_empty() && !tag.has_namespace {
                return None;
            }
            if !tag.is_empty {
                open.push(tag.name);
            }
            rest = after;
        }
        if open.is_empty() {
            return rest.is_empty().then_some(has_content);
        }
        let (text, _) = rest.split_once('<')?;
        has_content |= !text.trim().is_empty();
        if !has_known_entities(text) {
            return None;
        }
        rest = rest.get(text.len()..)?;
    }
}

struct Tag<'a> {
    name: &'a str,
    has_namespace: bool,
    /// `<br/>`.
    is_empty: bool,
}

/// What follows a `<`: the tag, and the rest after its `>`.
fn start(text: &str) -> Option<(Tag<'_>, &str)> {
    let (name, mut rest) =
        text.split_at_checked(text.find(|c: char| !c.is_ascii_alphanumeric())?)?;
    let has = |list: &str, word: &str| !word.is_empty() && list.contains(&format!(" {word} "));
    if !has(ELEMENTS, name) {
        return None;
    }
    let own = OWN
        .iter()
        .find(|(element, _)| *element == name)
        .map_or("", |(_, own)| own);
    let mut seen = Vec::new();
    let mut has_namespace = false;
    loop {
        let after = rest.trim_start();
        for (end, is_empty) in [(">", false), ("/>", true)] {
            if let Some(after) = after.strip_prefix(end) {
                return Some((
                    Tag {
                        name,
                        has_namespace,
                        is_empty,
                    },
                    after,
                ));
            }
        }
        // XML needs a space before each attribute.
        let (attribute, after) = after.split_once('=').filter(|_| after.len() < rest.len())?;
        let (attribute, after) = (attribute.trim_end(), after.trim_start());
        let quote = after.chars().next().filter(|c| ['"', '\''].contains(c))?;
        let (value, after) = after.strip_prefix(quote)?.split_once(quote)?;
        // In XML, any element may repeat its namespace.
        let is_namespace = attribute == "xmlns" && value == NAMESPACE;
        let is_known = is_namespace || has(ATTRIBUTES, attribute) || has(own, attribute);
        if !is_known
            || seen.contains(&attribute)
            || value.contains('<')
            || !has_known_entities(value)
        {
            return None;
        }
        has_namespace |= is_namespace;
        seen.push(attribute);
        rest = after;
    }
}

/// `&#169;`, `&#xA9;`, or a name that HTML 4 has, such as `&nbsp;`: R4 allows those too.
fn has_known_entities(text: &str) -> bool {
    text.split('&').skip(1).all(|part| {
        let Some((name, _)) = part.split_once(';') else {
            return false;
        };
        match name.strip_prefix('#') {
            Some(number) => {
                let code = match number.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => number.parse(),
                };
                code.ok().and_then(char::from_u32).is_some()
            }
            None => include_str!("entities.txt")
                .split_whitespace()
                .any(|known| known == name),
        }
    })
}
