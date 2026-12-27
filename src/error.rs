use std::fmt;

use crate::token::SourceLocation;

/// An error in the TeX input.
///
/// Its [`Display`](fmt::Display) text is the message of KaTeX, with the position of the error if known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    message: String,
}

/// UTF-16 code units shown on each side of the error.
const CONTEXT: usize = 15;

impl ParseError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Add the position and an excerpt of the input to the message, as KaTeX does.
    pub(crate) fn at(message: impl Into<String>, loc: Option<SourceLocation>) -> Self {
        let mut message = message.into();
        if let Some(loc) = loc.filter(|loc| loc.start <= loc.end) {
            add_context(&mut message, loc);
        }
        Self { message }
    }
}

/// KaTeX counts in UTF-16 code units, and may cut a surrogate pair in half.
/// The halves become U+FFFD here.
fn add_context(message: &mut String, loc: SourceLocation) {
    let before: Vec<u16> = loc.input[..loc.start].encode_utf16().collect();
    let after: Vec<u16> = loc.input[loc.end..].encode_utf16().collect();

    if loc.start == loc.input.len() {
        message.push_str(" at end of input: ");
    } else {
        message.push_str(&format!(" at position {}: ", before.len() + 1));
    }

    if before.len() > CONTEXT {
        message.push('\u{2026}');
    }
    let mut excerpt = before[before.len().saturating_sub(CONTEXT)..].to_vec();
    for unit in loc.input[loc.start..loc.end].encode_utf16() {
        excerpt.extend([unit, 0x332]);
    }
    excerpt.extend(after.iter().take(CONTEXT));
    message.push_str(&String::from_utf16_lossy(&excerpt));
    if after.len() > CONTEXT {
        message.push('\u{2026}');
    }
}

/// Same text as the `message` of KaTeX's `ParseError`.
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KaTeX parse error: {}", self.message)
    }
}

impl std::error::Error for ParseError {}
