//! Builds HTML from a parse tree.

mod accents;
mod arrays;
mod css;
mod delimiters;
mod expression;
mod fractions;
mod groups;
mod node;
mod operators;
mod options;
mod stretchy;
mod svg;
mod symbols;
mod vlist;

use bumpalo::{Bump, collections::Vec as BumpVec, vec as bump_vec};
use node::{Node, NodeRef};
use options::{MathStyle, Options};

use crate::{
    error::ParseError,
    options::{self as render_options, Strict},
    parse_node::Nodes,
    units::{Measurement, Unit},
};

struct Builder<'a> {
    arena: &'a Bump,
    strict: Strict,
    max_size: f64,
}

/// Write the HTML of a formula.
pub fn write_html<'a>(
    arena: &'a Bump,
    nodes: Nodes<'a>,
    render_options: &render_options::Options,
    out: &mut String,
) -> Result<(), ParseError> {
    let builder = Builder::new(arena, render_options);
    let options = Options::new(if render_options.display_mode {
        MathStyle::DISPLAY
    } else {
        MathStyle::TEXT
    });
    let mut node = builder.wrap(&["katex"], builder.root(nodes, &options)?, None);
    if render_options.display_mode {
        node = builder.wrap(&["katex-display"], node, None);
    }
    node.write(out);
    Ok(())
}

/// Write the input as HTML, with the error as its title.
pub fn write_error<'a>(
    arena: &'a Bump,
    tex: &'a str,
    error: &ParseError,
    render_options: &render_options::Options,
    out: &mut String,
) {
    let builder = Builder::new(arena, render_options);
    let node = builder.error(tex, error, &render_options.error_color);
    node.write(out);
}

impl<'a> Builder<'a> {
    fn new(arena: &'a Bump, options: &render_options::Options) -> Self {
        Builder {
            arena,
            strict: options.strict,
            max_size: options.max_size.max(0.0),
        }
    }

    fn empty_span(&self, classes: &[&'a str]) -> NodeRef<'a> {
        Node::span(self.arena, classes, BumpVec::new_in(self.arena), None)
    }

    /// A span with a single child.
    fn wrap(
        &self,
        classes: &[&'a str],
        child: NodeRef<'a>,
        options: Option<&Options<'a>>,
    ) -> NodeRef<'a> {
        let children = bump_vec![in self.arena; child];
        Node::span(self.arena, classes, children, options)
    }

    /// A horizontal line, drawn as a border.
    fn line(&self, class: &'static str, thickness: f64, options: &Options<'a>) -> NodeRef<'a> {
        let line = self.empty_span(&[class]);
        line.apply(options);
        line.height = thickness;
        line.set_em("border-bottom-width", thickness);
        line.max_font_size = 1.0;
        line
    }

    /// Convert a size to ems of the current size.
    fn em_size(&self, size: Measurement, options: &Options) -> f64 {
        let metrics = options.metrics();
        let scale = match size.unit.points() {
            Some(points) => points / metrics.pt_per_em / options.multiplier(),
            None if size.unit == Unit::Mu => metrics.css_em_per_mu,
            None => {
                // Always relative to the font of textstyle.
                let text_options = options.having_style(options.style.text());
                let metrics = text_options.metrics();
                let unit = if size.unit == Unit::Ex {
                    metrics.x_height
                } else {
                    metrics.quad
                };
                if options.style.is_tight() {
                    unit * (text_options.multiplier() / options.multiplier())
                } else {
                    unit
                }
            }
        };
        (size.number * scale).min(self.max_size)
    }
}

#[cfg(test)]
mod tests;
