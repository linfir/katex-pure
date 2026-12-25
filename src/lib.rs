//! Port of KaTeX in pure Rust, for server-side rendering.

// Not used yet.
#[allow(dead_code)]
mod data;
mod error;
mod options;

pub use error::ParseError;
pub use options::{Options, Strict};

/// Render a TeX expression to HTML, like `katex.renderToString` with `output: "html"`.
pub fn render_to_string(_tex: &str, _options: &Options) -> Result<String, ParseError> {
    Err(ParseError::new("not implemented"))
}
