use crate::{error::ParseError, token::SourceLocation};

/// What to do with input that KaTeX understands but LaTeX would not accept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strict {
    /// Accept it.
    Ignore,
    /// Same as `Ignore`: warnings are not reported.
    #[default]
    Warn,
    /// Return an error.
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
///
/// ```
/// use katex_pure::{Options, Strict};
///
/// let options = Options {
///     display_mode: true,
///     strict: Strict::Error,
///     ..Options::default()
/// };
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Render as a displayed equation, rather than inline.
    pub display_mode: bool,
    /// If false, errors are rendered in `error_color` instead of returned.
    pub throw_on_error: bool,
    /// CSS color of errors, and of commands that need [`trust`](Self::trust) without having it.
    pub error_color: String,
    /// Macro names, with their backslash, and their expansions.
    /// Expansions can use arguments, from `#1` to `#9`.
    pub macros: Vec<(String, String)>,
    /// Make `\color` take its content as an argument, like `\textcolor`.
    /// Otherwise it changes the color until the end of the group, as in LaTeX.
    pub color_is_text_color: bool,
    /// What to do with input that LaTeX would not accept.
    pub strict: Strict,
    /// Allow `\href`, `\url`, `\includegraphics` and `\htmlClass` with its variants.
    /// Any URL is then accepted, including `javascript:` ones, so do not use it on untrusted input.
    pub trust: bool,
    /// Cap on user-specified sizes, in ems.
    /// Negative values count as 0.
    pub max_size: f64,
    /// Cap on the number of macro expansions, which stops infinite loops.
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
