//! Port of KaTeX in pure Rust, for server-side rendering.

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

/// Render a TeX expression to HTML, like `katex.renderToString` with `output: "html"`.
pub fn render_to_string(tex: &str, options: &Options) -> Result<String, ParseError> {
    let arena = Bump::new();
    let mut html = String::new();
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
