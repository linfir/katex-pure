//! Fractions and square roots, from KaTeX's `genfrac.ts` and `sqrt.ts`.

use bumpalo::vec as bump_vec;

use super::{
    Builder,
    node::{Node, NodeRef},
    options::{MathStyle, Options},
    vlist::{Position, VElem, VItem},
};
use crate::{
    error::ParseError,
    parse_node::{GenFrac, ParseNode},
};

impl<'a> Builder<'a> {
    /// Rule 15 of appendix G of the TeXbook.
    pub fn fraction(
        &self,
        frac: &GenFrac<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let style = options.style;
        let metrics = options.metrics();
        let numer_options = options.having_style(style.frac_num());
        let numer = self.resized_group(&frac.numer, &numer_options, options)?;
        if frac.continued {
            // Add a strut, with the dimensions of the TeXbook page 353.
            numer.height = numer.height.max(8.5 / metrics.pt_per_em);
            numer.depth = numer.depth.max(3.5 / metrics.pt_per_em);
        }
        let denom_options = options.having_style(style.frac_den());
        let denom = self.resized_group(&frac.denom, &denom_options, options)?;

        let default_thickness = metrics.default_rule_thickness;
        let thickness = match frac.bar_size {
            _ if !frac.has_bar_line => 0.0,
            Some(size) => match self.em_size(size, options) {
                0.0 => default_thickness,
                size => size.max(0.0),
            },
            None => default_thickness,
        };
        let spacing = if frac.has_bar_line {
            thickness
        } else {
            default_thickness
        };

        // Rule 15b
        let has_thickness = thickness > 0.0;
        let (mut numer_shift, clearance, mut denom_shift) = if style.is_display() {
            let factor = if has_thickness { 3.0 } else { 7.0 };
            (metrics.num1, factor * spacing, metrics.denom1)
        } else if has_thickness {
            (metrics.num2, spacing, metrics.denom2)
        } else {
            (metrics.num3, 3.0 * spacing, metrics.denom2)
        };

        let list = if frac.has_bar_line {
            // Rule 15d
            let axis_height = metrics.axis_height;
            let gap = (numer_shift - numer.depth) - (axis_height + 0.5 * thickness);
            if gap < clearance {
                numer_shift += clearance - gap;
            }
            let gap = (axis_height - 0.5 * thickness) - (denom.height - denom_shift);
            if gap < clearance {
                denom_shift += clearance - gap;
            }
            let line = self.line("frac-line", thickness, options);
            self.shifted_vlist([
                (VElem::new(denom), denom_shift),
                (VElem::new(line), -(axis_height - 0.5 * thickness)),
                (VElem::new(numer), -numer_shift),
            ])
        } else {
            // Rule 15c
            let gap = (numer_shift - numer.depth) - (denom.height - denom_shift);
            if gap < clearance {
                numer_shift += 0.5 * (clearance - gap);
                denom_shift += 0.5 * (clearance - gap);
            }
            self.shifted_vlist([
                (VElem::new(denom), denom_shift),
                (VElem::new(numer), -numer_shift),
            ])
        };

        // Rule 15e
        let delim_size = if style.is_display() {
            metrics.delim1
        } else if style.level == 3 {
            options.having_style(MathStyle::SCRIPT).metrics().delim2
        } else {
            metrics.delim2
        };
        let delim = |delim: Option<&'a str>, class| match delim {
            Some(delim) => self.centered_delim(delim, delim_size, options, &[class]),
            None => Ok(self.null_delim(options, class)),
        };
        let left = delim(frac.left_delim, "mopen")?;
        let right = if frac.continued {
            self.empty_span(&[])
        } else {
            delim(frac.right_delim, "mclose")?
        };
        let list = self.wrap(&["mfrac"], list, None);
        let children = bump_vec![in self.arena; left, list, right];
        Ok(Node::span(self.arena, &["mord"], children, Some(options)))
    }

    /// Rule 11 of appendix G of the TeXbook.
    pub fn sqrt(
        &self,
        body: &ParseNode<'a>,
        index: Option<&'a ParseNode<'a>>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let metrics = options.metrics();
        let inner = self.group(body, &options.having_style(options.style.cramp()))?;
        if inner.height == 0.0 {
            inner.height = metrics.x_height;
        }
        let inner = self.unwrap_fragment(inner, options);
        let (height, depth) = (inner.height, inner.depth);

        let theta = metrics.default_rule_thickness;
        let phi = if options.style.is_display() {
            metrics.x_height
        } else {
            theta
        };
        let mut clearance = theta + phi / 4.0;
        let surd = self.surd(height + depth + clearance + theta, options)?;
        let thickness = surd.line_width;

        // Center the content if the image is taller than needed.
        let surd_depth = surd.node.height - thickness;
        if surd_depth > height + depth + clearance {
            clearance = (clearance + surd_depth - height - depth) / 2.0;
        }
        let shift = surd.node.height - height - clearance - thickness;

        inner.set_em("padding-left", surd.advance_width);
        let body = self.vlist(
            Position::Shift(0.0),
            [
                VItem::Elem(VElem {
                    classes: &["svg-align"],
                    ..VElem::new(inner)
                }),
                VItem::Kern(-(height + shift)),
                VItem::Elem(VElem::new(surd.node)),
                VItem::Kern(thickness),
            ],
        );

        let mut children = bump_vec![in self.arena];
        if let Some(index) = index {
            let index_options = options.having_style(MathStyle::SCRIPT_SCRIPT);
            let index = self.resized_group(index, &index_options, options)?;
            // From the definition of \r@@t in TeX.
            let shift = 0.6 * (body.height - body.depth);
            let index = self.vlist(Position::Shift(-shift), [VItem::Elem(VElem::new(index))]);
            children.push(self.wrap(&["katex-root"], index, None));
        }
        children.push(body);
        let classes = &["mord", "sqrt"];
        Ok(Node::span(self.arena, classes, children, Some(options)))
    }
}
