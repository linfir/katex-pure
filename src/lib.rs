//! Port of KaTeX in pure Rust, for server-side rendering.

// Some parts are not used yet.
#[allow(dead_code)]
mod build;
#[allow(dead_code)]
mod data;
mod error;
#[allow(dead_code)]
mod gullet;
#[allow(dead_code)]
mod lexer;
mod options;
#[allow(dead_code)]
mod parse_node;
#[allow(dead_code)]
mod parser;
#[allow(dead_code)]
mod token;
#[allow(dead_code)]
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
