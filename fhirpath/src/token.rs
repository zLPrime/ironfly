//! Splits a path into names, texts and symbols.

use crate::{Error, error};

#[derive(Debug, PartialEq)]
pub enum Token {
    Name(String),
    /// A name in backticks, which can also be that of an operator.
    Quoted(String),
    Text(String),
    Number(String),
    This,
    Symbol(&'static str),
    End,
}

pub struct Tokens<'t> {
    text: &'t str,
    rest: &'t str,
}

impl<'t> Tokens<'t> {
    pub fn new(text: &'t str) -> Self {
        Tokens { text, rest: text }
    }

    fn at(&self) -> usize {
        self.text.len() - self.rest.len()
    }

    /// The next token, and where it starts.
    pub fn next(&mut self) -> Result<(usize, Token), Error> {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
        let at = self.at();
        for comment in ["//", "/*"] {
            if self.rest.starts_with(comment) {
                return Err(error(at, format!("{comment} isn't supported")));
            }
        }
        for symbol in [
            "!=", "<=", ">=", "=", "<", ">", "+", "-", "*", "/", ".", ",", "(", ")", "[", "]", "%",
        ] {
            if let Some(rest) = self.rest.strip_prefix(symbol) {
                self.rest = rest;
                return Ok((at, Token::Symbol(symbol)));
            }
        }
        let token = match self.rest.chars().next() {
            None => Token::End,
            Some('\'') => Token::Text(self.quoted('\'')?),
            Some('`') => Token::Quoted(self.quoted('`')?),
            Some('$') => match self.take(|c| c == '$' || is_letter(c)) {
                "$this" => Token::This,
                other => return Err(error(at, format!("{other} isn't supported"))),
            },
            Some('0'..='9') => Token::Number(self.number()),
            Some(c) if is_letter(c) => Token::Name(self.take(is_letter).into()),
            Some(c) => return Err(error(at, format!("{c} isn't supported"))),
        };
        Ok((at, token))
    }

    /// `1.5`, but only the `1` of `1.exists()`.
    fn number(&mut self) -> String {
        let is_digit = |c: char| c.is_ascii_digit();
        let whole = self.take(is_digit);
        match self.rest.strip_prefix('.') {
            Some(rest) if rest.starts_with(is_digit) => {
                self.rest = rest;
                format!("{whole}.{}", self.take(is_digit))
            }
            _ => whole.into(),
        }
    }

    fn take(&mut self, belongs: impl Fn(char) -> bool) -> &'t str {
        let end = self.rest.find(|c| !belongs(c)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at_checked(end).unwrap_or_default();
        self.rest = rest;
        taken
    }

    /// The text up to the next `quote`, without its escapes: <https://hl7.org/fhirpath/N1/#string>.
    fn quoted(&mut self, quote: char) -> Result<String, Error> {
        let at = self.at();
        // UTF-16, as an emoji can be two escapes: `\uD83D\uDE00`.
        let mut units = Vec::new();
        let mut chars = self.rest.chars();
        chars.next();
        loop {
            let next = chars.next();
            let c = match next {
                None => return Err(error(at, format!("{quote} without its end"))),
                Some('\\') => match chars.next() {
                    Some('n') => '\n',
                    Some('r') => '\r',
                    Some('t') => '\t',
                    Some('f') => '\u{c}',
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        // `from_str_radix` would also take `+041`.
                        let unit = Some(&hex).filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
                        match unit.and_then(|h| u16::from_str_radix(h, 16).ok()) {
                            Some(unit) if hex.len() == 4 => units.push(unit),
                            _ => return Err(error(at, "\\u needs four hexadecimal digits")),
                        }
                        continue;
                    }
                    // `\'` is `'`, and so is `\p` a `p`.
                    Some(c) => c,
                    None => continue,
                },
                Some(c) if c == quote => break,
                Some(c) => c,
            };
            units.extend(c.encode_utf16(&mut [0; 2]).iter());
        }
        self.rest = chars.as_str();
        String::from_utf16(&units).map_err(|_| error(at, "half of a \\u pair"))
    }
}

fn is_letter(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric()
}

impl Token {
    pub fn unexpected(&self, at: usize) -> Error {
        let what = match self {
            Token::Name(name) | Token::Number(name) => name.clone(),
            Token::Quoted(name) => format!("`{name}`"),
            Token::Text(text) => format!("'{text}'"),
            Token::This => "$this".into(),
            Token::Symbol(symbol) => (*symbol).into(),
            Token::End => "the end".into(),
        };
        error(at, format!("{what} isn't supported here"))
    }
}
