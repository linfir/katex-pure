use std::fmt;

/// An error in the TeX input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    message: String,
}

impl ParseError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Same text as the `message` of KaTeX's `ParseError`.
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KaTeX parse error: {}", self.message)
    }
}

impl std::error::Error for ParseError {}
