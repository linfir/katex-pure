#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

#[cfg(feature = "assets")]
pub mod assets;
mod build;
mod data;
mod error;
mod gullet;
mod lexer;
mod options;
mod parse_node;
mod parser;
mod token;
mod units;

use bumpalo::Bump;
pub use error::ParseError;
pub use options::{Options, Strict};

/// Enough for most formulas without allocating again.
const ARENA_CAPACITY: usize = 16 * 1024;
/// Usual size of the HTML, relative to the one of the input.
const HTML_RATIO: usize = 32;

/// Render a TeX expression to HTML, like `katex.renderToString` with `output: "html"`.
///
/// The input is the formula alone, without `$` around it.
///
/// # Errors
///
/// Fails if the input is invalid, unless [`Options::throw_on_error`] is false.
///
/// # Examples
///
/// ```
/// use katex_pure::{Options, render_to_string};
///
/// let html = render_to_string("x", &Options::default())?;
/// assert!(html.contains("<span class=\"mord mathnormal\">x</span>"));
/// # Ok::<(), katex_pure::ParseError>(())
/// ```
pub fn render_to_string(tex: &str, options: &Options) -> Result<String, ParseError> {
    let arena = Bump::with_capacity(ARENA_CAPACITY);
    let mut html = String::with_capacity(HTML_RATIO * tex.len());
    let result = parser::parse(&arena, tex, options)
        .and_then(|nodes| build::write_html(&arena, nodes, options, &mut html));
    match result {
        Ok(()) => Ok(html),
        Err(error) if options.throw_on_error => Err(error),
        Err(error) => {
            build::write_error(&arena, tex, &error, options, &mut html);
            Ok(html)
        }
    }
}
