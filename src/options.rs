use crate::{error::ParseError, token::SourceLocation};

/// What to do with input that LaTeX would not accept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strict {
    Ignore,
    /// Same as `Ignore`: warnings are not reported.
    #[default]
    Warn,
    Error,
}

impl Strict {
    /// Fail in `Error` mode on input that LaTeX would not accept.
    /// Warnings are not reported.
    pub(crate) fn report(
        self,
        code: &str,
        message: &str,
        loc: Option<SourceLocation>,
    ) -> Result<(), ParseError> {
        if self != Strict::Error {
            return Ok(());
        }
        Err(ParseError::at(
            format!(
                "LaTeX-incompatible input and strict mode is set to 'error': {message} [{code}]"
            ),
            loc,
        ))
    }
}

/// Rendering options, with the same defaults as KaTeX.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub display_mode: bool,
    /// If false, errors are rendered in `error_color` instead of returned.
    pub throw_on_error: bool,
    pub error_color: String,
    /// Macro names, with their backslash, and their expansions.
    pub macros: Vec<(String, String)>,
    pub color_is_text_color: bool,
    pub strict: Strict,
    /// Allow commands such as `\href` and `\includegraphics`.
    pub trust: bool,
    /// Cap on user-specified sizes, in ems.
    /// Negative values count as 0.
    pub max_size: f64,
    /// Cap on the number of macro expansions.
    pub max_expand: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            display_mode: false,
            throw_on_error: true,
            error_color: "#cc0000".to_owned(),
            macros: Vec::new(),
            color_is_text_color: false,
            strict: Strict::default(),
            trust: false,
            max_size: f64::INFINITY,
            max_expand: 1000,
        }
    }
}
