//! Operators and their limits, from KaTeX's `op.ts`, `operatorname.ts` and `assembleSupSub.ts`.

use bumpalo::{collections::Vec as BumpVec, vec as bump_vec};

use super::{
    Builder,
    css::Value,
    expression::GroupKind,
    node::{Kind, Node, NodeRef},
    options::Options,
    vlist::{Position, VElem, VItem},
};
use crate::{
    data::{Font, Group, Mode},
    error::ParseError,
    parse_node::{MathFont, Nodes, Op, OpContent, ParseNode, Symbol},
};

/// Superscript and subscript to place above and below an operator.
type Limits<'a> = (Option<&'a ParseNode<'a>>, Option<&'a ParseNode<'a>>);

impl<'a> Builder<'a> {
    pub fn op(
        &self,
        op: &Op<'a>,
        limits: Option<Limits<'a>>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let base = match op.content {
            OpContent::Symbol(name) => self.op_symbol(name, options)?,
            OpContent::Body(body) => {
                let mut children = self.expression(body, options, GroupKind::Real)?;
                match &children[..] {
                    [node] if matches!(node.kind, Kind::Symbol(_)) => {
                        let node = children.pop().expect("there is one child");
                        node.classes[0] = "mop";
                        node.is_demoted.set(false);
                        node
                    }
                    _ => Node::span(self.arena, &["mop"], children, Some(options)),
                }
            }
            OpContent::Name(name) => {
                // Without the backslash.
                let mut children = BumpVec::with_capacity_in(name.len(), self.arena);
                for (i, c) in name.char_indices().skip(1) {
                    let letter = &name[i..i + c.len_utf8()];
                    children.push(self.math_symbol(letter, op.mode, options, None)?);
                }
                Node::span(self.arena, &["mop"], children, Some(options))
            }
        };

        // Center a symbol on the axis (rule 13 of appendix G of the TeXbook).
        let is_symbol = matches!(base.kind, Kind::Symbol(_)) || op.has_oval();
        let (shift, slant) = if is_symbol && !op.suppress_base_shift {
            let shift = (base.height - base.depth) / 2.0 - options.metrics().axis_height;
            (shift, base.italic)
        } else {
            (0.0, 0.0)
        };
        if let Some(limits) = limits {
            return self.with_limits(base, limits, options, slant, shift);
        }
        if shift != 0.0 {
            base.set_style("position", Value::Str("relative"));
            base.set_em("top", shift);
        }
        Ok(base)
    }

    fn op_symbol(&self, name: &'a str, options: &Options<'a>) -> Result<NodeRef<'a>, ParseError> {
        let is_large = options.style.is_display() && name != "\\smallint";
        let (font, class) = if is_large {
            (Font::Size2Regular, "large-op")
        } else {
            (Font::Size1Regular, "small-op")
        };
        // Draw an oval over the integrals that the fonts lack.
        let (glyph, is_triple) = match name {
            "\\oiint" => ("\\iint", Some(false)),
            "\\oiiint" => ("\\iiint", Some(true)),
            _ => (name, None),
        };
        let classes = &["mop", "op-symbol", class];
        let symbol = self.symbol(glyph, font, Mode::Math, options, classes)?;
        let Some(is_triple) = is_triple else {
            return Ok(symbol);
        };
        let italic = symbol.italic;
        let oval = self.integral_oval(is_triple, is_large, options);
        let oval_shift = if is_large { 0.08 } else { 0.0 };
        let list = self.shifted_vlist([(VElem::new(symbol), 0.0), (VElem::new(oval), oval_shift)]);
        list.classes.insert(0, "mop");
        list.italic = italic;
        Ok(list)
    }

    pub fn operator_name(
        &self,
        body: Nodes<'a>,
        limits: Option<Limits<'a>>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let body = self
            .arena
            .alloc_slice_fill_iter(body.iter().map(|node| match node {
                ParseNode::Symbol(symbol) => ParseNode::Symbol(Symbol {
                    group: Group::Textord,
                    ..*symbol
                }),
                _ => *node,
            }));
        let font_options = options.with_font(Some(MathFont::Rm));
        let mut children = self.expression(body, &font_options, GroupKind::Real)?;
        for child in &mut children {
            if let Kind::Symbol(symbol) = &mut child.kind
                && symbol.text.contains(['\u{2212}', '\u{2217}'])
            {
                // Like KaTeX, only replace the first one of each.
                let text = symbol.text.replacen('\u{2212}', "-", 1);
                symbol.text = self.arena.alloc_str(&text.replacen('\u{2217}', "*", 1));
            }
        }
        let base = Node::span(self.arena, &["mop"], children, Some(options));
        match limits {
            Some(limits) => self.with_limits(base, limits, options, 0.0, 0.0),
            None => Ok(base),
        }
    }

    /// Place limits above and below an operator (rule 13a).
    /// `slant` is its italic correction, and `shift` how far down to move it.
    fn with_limits(
        &self,
        base: NodeRef<'a>,
        (sup, sub): Limits<'a>,
        options: &Options<'a>,
        slant: f64,
        shift: f64,
    ) -> Result<NodeRef<'a>, ParseError> {
        let base = self.wrap(&[], base, None);
        let (base_height, base_depth) = (base.height, base.depth);
        let metrics = options.metrics();
        let margin = metrics.big_op_spacing5;

        let mut items = BumpVec::with_capacity_in(7, self.arena);
        let mut bottom = base_depth + shift;
        let build = |node, style| self.resized_group(node, &options.having_style(style), options);
        // Same order as KaTeX, so that errors are the same.
        let sup = sup
            .map(|node| build(node, options.style.sup()))
            .transpose()?;
        if let Some(sub) = sub {
            let sub = build(sub, options.style.sub())?;
            let kern = metrics
                .big_op_spacing2
                .max(metrics.big_op_spacing4 - sub.height);
            bottom = margin + sub.height + sub.depth + kern + base_depth + shift;
            items.push(VItem::Kern(margin));
            items.push(VItem::Elem(VElem {
                margin_left: Some(-slant),
                ..VElem::new(sub)
            }));
            items.push(VItem::Kern(kern));
        }
        items.push(VItem::Elem(VElem::new(base)));
        let position = if sup.is_some() {
            Position::Bottom(bottom)
        } else {
            Position::Top(base_height - shift)
        };
        if let Some(sup) = sup {
            let kern = metrics
                .big_op_spacing1
                .max(metrics.big_op_spacing3 - sup.depth);
            items.push(VItem::Kern(kern));
            items.push(VItem::Elem(VElem {
                margin_left: Some(slant),
                ..VElem::new(sup)
            }));
            items.push(VItem::Kern(margin));
        }

        let mut children = bump_vec![in self.arena];
        if slant != 0.0 && sub.is_some_and(|sub| !sub.is_character_box()) {
            // Make up for the negative margin of the lower limit.
            let spacer = self.empty_span(&["mspace"]);
            spacer.apply(options);
            spacer.set_em("margin-right", slant);
            children.push(spacer);
        }
        children.push(self.vlist(position, items));
        let classes = &["mop", "op-limits"];
        Ok(Node::span(self.arena, classes, children, Some(options)))
    }
}
