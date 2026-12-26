//! Builders of the nodes of the parse tree, from the `htmlBuilder` of KaTeX's `functions/*.ts`.

use bumpalo::{collections::Vec as BumpVec, vec as bump_vec};

use super::{
    Builder,
    expression::{AtomClass, GroupKind},
    node::{Kind, Node, NodeRef},
    options::{MathStyle, Options, TextFamily, TextShape, TextWeight, reset_size_class},
    vlist::{Position, VElem, VItem},
};
use crate::{
    data::{Font, Group, Mode},
    error::ParseError,
    parse_node::{MathClass, Nodes, ParseNode, Symbol, TextFont},
};

impl<'a> Builder<'a> {
    pub fn group(
        &self,
        node: &ParseNode<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        match node {
            ParseNode::Symbol(symbol) => self.symbol_group(symbol, options),
            ParseNode::OrdGroup(group) => {
                if group.semisimple {
                    self.partial_group(group.body, options)
                } else {
                    self.real_group(&["mord"], group.body, options)
                }
            }
            ParseNode::SupSub { base, sup, sub } => self.sup_sub(*base, *sup, *sub, options),
            ParseNode::Text { body, font } => {
                let options = with_text_font(options, *font);
                self.real_group(&["mord", "text"], body, &options)
            }
            ParseNode::Font { body, font } => self.group(body, &options.with_font(Some(*font))),
            ParseNode::Color { color, body } => {
                self.partial_group(body, &options.with_color(color))
            }
            ParseNode::Styling {
                body,
                style,
                reset_font,
            } => {
                let mut new_options = options.having_style((*style).into());
                if *reset_font {
                    new_options.font = None;
                }
                self.sizing(body, &new_options, options)
            }
            ParseNode::Sizing { body, size } => {
                self.sizing(body, &options.having_size(*size), options)
            }
            ParseNode::MathClass { body, class } => {
                self.real_group(&[class_name(*class)], body, options)
            }
            ParseNode::Kern(size) => Ok(self.glue(*size, options)),
            ParseNode::Verb { body, star } => self.verb(body, *star, options),
            _ => Err(ParseError::new(format!(
                "HTML of {} is not implemented",
                node.type_name()
            ))),
        }
    }

    /// Build a group whose size may differ from the one of its parent.
    pub fn resized_group(
        &self,
        node: &ParseNode<'a>,
        options: &Options<'a>,
        parent: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let node = self.group(node, options)?;
        if options.size == parent.size {
            return Ok(node);
        }
        let node = self.wrap(options.sizing_classes(parent), node, Some(options));
        let ratio = options.multiplier() / parent.multiplier();
        node.height *= ratio;
        node.depth *= ratio;
        Ok(node)
    }

    fn real_group(
        &self,
        classes: &[&'a str],
        body: Nodes<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let children = self.expression(body, options, GroupKind::Real)?;
        Ok(Node::span(self.arena, classes, children, Some(options)))
    }

    fn partial_group(
        &self,
        body: Nodes<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let children = self.expression(body, options, GroupKind::Partial)?;
        Ok(Node::fragment(self.arena, children))
    }

    fn symbol_group(
        &self,
        symbol: &Symbol<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let class = match symbol.group {
            Group::Mathord | Group::Textord => return self.ord(symbol, options),
            Group::Spacing => return self.space(symbol, options),
            Group::Bin => "mbin",
            Group::Close => "mclose",
            Group::Inner => "minner",
            Group::Open => "mopen",
            Group::Punct => "mpunct",
            Group::Rel => "mrel",
            Group::AccentToken | Group::OpToken => {
                return Err(ParseError::new(format!(
                    "Got group of unknown type: '{}'",
                    ParseNode::Symbol(*symbol).type_name()
                )));
            }
        };
        self.math_symbol(symbol.text, symbol.mode, options, Some(class))
    }

    fn space(&self, symbol: &Symbol<'a>, options: &Options<'a>) -> Result<NodeRef<'a>, ParseError> {
        let class = match symbol.text {
            " " | "\\ " | "\\space" => None,
            "~" | "\\nobreakspace" => Some("nobreak"),
            "\\nobreak" | "\\allowbreak" => {
                let node = self.empty_span(&["mspace", &symbol.text[1..]]);
                node.apply(options);
                return Ok(node);
            }
            text => {
                return Err(ParseError::new(format!("Unknown type of space \"{text}\"")));
            }
        };
        if symbol.mode == Mode::Text {
            let node = self.ord(symbol, options)?;
            node.classes.extend(class);
            return Ok(node);
        }
        let space = self.math_symbol(symbol.text, symbol.mode, options, None)?;
        let classes = ["mspace", class.unwrap_or_default()];
        let len = 1 + usize::from(class.is_some());
        Ok(self.wrap(&classes[..len], space, Some(options)))
    }

    /// Build nodes in another size or style, so that they fit in their parent.
    fn sizing(
        &self,
        body: Nodes<'a>,
        options: &Options<'a>,
        parent: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let mut children = self.expression(body, options, GroupKind::Partial)?;
        let ratio = options.multiplier() / parent.multiplier();
        for child in &mut children {
            match child.classes.iter().position(|c| *c == "katex-sizing") {
                None => {
                    let classes = options.sizing_classes(parent);
                    child.classes.extend_from_slice(classes);
                }
                // Nested size changes: replace the size that the child starts from.
                Some(i) => {
                    if child.classes.get(i + 1) == Some(&reset_size_class(options.size)) {
                        child.classes[i + 1] = reset_size_class(parent.size);
                    }
                }
            }
            child.height *= ratio;
            child.depth *= ratio;
        }
        Ok(Node::fragment(self.arena, children))
    }

    fn verb(
        &self,
        body: &'a str,
        star: bool,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let text_options = options.having_style(options.style.text());
        let mut children = BumpVec::new_in(self.arena);
        for (i, c) in body.char_indices() {
            let text = match c {
                ' ' if star => "\u{2423}",
                ' ' => "\u{a0}",
                '~' => "\\textasciitilde",
                _ => &body[i..i + c.len_utf8()],
            };
            children.push(self.symbol(
                text,
                Font::TypewriterRegular,
                Mode::Text,
                &text_options,
                &["mord", "texttt"],
            )?);
        }
        self.combine_symbols(&mut children);
        let mut classes = bump_vec![in self.arena; "mord", "text"];
        classes.extend_from_slice(text_options.sizing_classes(options));
        let options = Some(&text_options);
        Ok(Node::span(self.arena, &classes, children, options))
    }

    /// Superscript and subscript, placed by rule 18 of appendix G of the TeXbook.
    fn sup_sub(
        &self,
        base_node: Option<&'a ParseNode<'a>>,
        sup: Option<&'a ParseNode<'a>>,
        sub: Option<&'a ParseNode<'a>>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let base = match base_node {
            Some(node) => self.group(node, options)?,
            None => self.empty_span(&[]),
        };
        let metrics = options.metrics();
        let multiplier = options.multiplier();
        let is_character = base_node.is_some_and(ParseNode::is_character_box);

        // Rule 18a
        let mut sup_shift = 0.0;
        let mut sub_shift = 0.0;
        let sup = match sup {
            Some(node) => {
                let new_options = options.having_style(options.style.sup());
                if !is_character {
                    let drop = new_options.metrics().sup_drop;
                    sup_shift = base.height - drop * new_options.multiplier() / multiplier;
                }
                Some(self.resized_group(node, &new_options, options)?)
            }
            None => None,
        };
        let sub = match sub {
            Some(node) => {
                let new_options = options.having_style(options.style.sub());
                if !is_character {
                    let drop = new_options.metrics().sub_drop;
                    sub_shift = base.depth + drop * new_options.multiplier() / multiplier;
                }
                Some(self.resized_group(node, &new_options, options)?)
            }
            None => None,
        };

        // Rule 18c
        let min_sup_shift = if options.style == MathStyle::DISPLAY {
            metrics.sup1
        } else if options.style.cramped {
            metrics.sup3
        } else {
            metrics.sup2
        };
        let margin_right = Some((0.5 / metrics.pt_per_em) / multiplier);
        // The italic correction of a single symbol does not apply to its subscript.
        let margin_left = match &base.kind {
            Kind::Symbol(symbol) => Some(-symbol.italic),
            _ => None,
        };
        let sup_elem = |node| VElem {
            margin_right,
            ..VElem::new(node)
        };
        let sub_elem = |node| VElem {
            margin_left,
            ..sup_elem(node)
        };

        let scripts = match (sup, sub) {
            (Some(sup), Some(sub)) => {
                sup_shift = sup_shift
                    .max(min_sup_shift)
                    .max(sup.depth + 0.25 * metrics.x_height);
                sub_shift = sub_shift.max(metrics.sub2);
                // Rule 18e
                let min_gap = 4.0 * metrics.default_rule_thickness;
                if (sup_shift - sup.depth) - (sub.height - sub_shift) < min_gap {
                    sub_shift = min_gap - (sup_shift - sup.depth) + sub.height;
                    let psi = 0.8 * metrics.x_height - (sup_shift - sup.depth);
                    if psi > 0.0 {
                        sup_shift += psi;
                        sub_shift -= psi;
                    }
                }
                self.shifted_vlist([(sub_elem(sub), sub_shift), (sup_elem(sup), -sup_shift)])
            }
            (None, Some(sub)) => {
                // Rule 18b
                let shift = sub_shift
                    .max(metrics.sub1)
                    .max(sub.height - 0.8 * metrics.x_height);
                self.vlist(Position::Shift(shift), [VItem::Elem(sub_elem(sub))])
            }
            (Some(sup), None) => {
                // Rules 18c and d
                let shift = sup_shift
                    .max(min_sup_shift)
                    .max(sup.depth + 0.25 * metrics.x_height);
                self.vlist(Position::Shift(-shift), [VItem::Elem(sup_elem(sup))])
            }
            (None, None) => unreachable!("there is a superscript or a subscript"),
        };

        let class = AtomClass::of_last(base).unwrap_or(AtomClass::Ord);
        let scripts = self.wrap(&["msupsub"], scripts, None);
        let children = bump_vec![in self.arena; base, scripts];
        Ok(Node::span(
            self.arena,
            &[class.name()],
            children,
            Some(options),
        ))
    }
}

fn class_name(class: MathClass) -> &'static str {
    match class {
        MathClass::Ord => "mord",
        MathClass::Op => "mop",
        MathClass::Bin => "mbin",
        MathClass::Rel => "mrel",
        MathClass::Open => "mopen",
        MathClass::Close => "mclose",
        MathClass::Punct => "mpunct",
        MathClass::Inner => "minner",
    }
}

fn with_text_font<'a>(options: &Options<'a>, font: Option<TextFont>) -> Options<'a> {
    let Some(font) = font else {
        return *options;
    };
    let mut options = options.with_font(None);
    match font {
        TextFont::Text => options.shape = None,
        TextFont::Rm => options.family = Some(TextFamily::Roman),
        TextFont::Sf => options.family = Some(TextFamily::SansSerif),
        TextFont::Tt => options.family = Some(TextFamily::Typewriter),
        TextFont::Bf => options.weight = Some(TextWeight::Bold),
        TextFont::Md => options.weight = Some(TextWeight::Medium),
        TextFont::It => options.shape = Some(TextShape::Italic),
        TextFont::Up => options.shape = Some(TextShape::Upright),
        TextFont::Emph => {
            options.shape = Some(match options.shape {
                Some(TextShape::Italic) => TextShape::Upright,
                _ => TextShape::Italic,
            });
        }
    }
    options
}
