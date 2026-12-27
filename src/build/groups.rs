//! Builders of the nodes of the parse tree, from the `htmlBuilder` of KaTeX's `functions/*.ts`.

use bumpalo::{collections::Vec as BumpVec, vec as bump_vec};

use super::{
    Builder,
    css::{Value, write_escaped},
    expression::{AtomClass, GroupKind, set_strut_size},
    node::{Kind, Node, NodeRef},
    options::{MathStyle, Options, TextFamily, TextShape, TextWeight, reset_size_class},
    vlist::{Position, VElem, VItem},
};
use crate::{
    data::{Font, Group, Mode},
    error::ParseError,
    parse_node::{IncludeGraphics, Lap, MathClass, Nodes, ParseNode, Rule, Symbol, TextFont},
    units::Measurement,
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
            ParseNode::SupSub { base, sup, sub } => match base {
                Some(ParseNode::Op(op))
                    if op.limits && (options.style.is_display() || op.always_handle_sup_sub) =>
                {
                    self.op(op, Some((*sup, *sub)), options)
                }
                Some(ParseNode::OperatorName {
                    body,
                    limits,
                    always_handle_sup_sub: true,
                }) if options.style.is_display() || *limits => {
                    self.operator_name(body, Some((*sup, *sub)), options)
                }
                Some(ParseNode::Accent(accent)) if accent.base.is_character_box() => {
                    self.accent_with_scripts(accent, *sup, *sub, options)
                }
                Some(ParseNode::HorizBrace {
                    label,
                    base,
                    is_over,
                }) if sub.is_none() == *is_over => {
                    self.brace(label, base, *is_over, (*sup, *sub), options)
                }
                _ => self.sup_sub(*base, *sup, *sub, options),
            },
            ParseNode::Op(op) => self.op(op, None, options),
            ParseNode::OperatorName { body, .. } => self.operator_name(body, None, options),
            ParseNode::GenFrac(frac) => self.fraction(frac, options),
            ParseNode::Sqrt { body, index } => self.sqrt(body, *index, options),
            ParseNode::DelimSizing { delim, size, class } => {
                let class = class_name(*class);
                if *delim == "." {
                    Ok(self.empty_span(&[class]))
                } else {
                    self.sized_delim(delim, *size, options, &[class])
                }
            }
            ParseNode::LeftRight(group) => self.left_right(group, options),
            ParseNode::Middle { delim } => self.middle(delim, options),
            ParseNode::MathChoice(choice) => {
                let body = match options.style.level {
                    0 => choice.display,
                    1 => choice.text,
                    2 => choice.script,
                    _ => choice.script_script,
                };
                self.partial_group(body, options)
            }
            ParseNode::HtmlMathml(body) => self.partial_group(body, options),
            ParseNode::Phantom(body) => self.partial_group(body, &options.with_phantom()),
            ParseNode::HBox(body) => self.partial_group(body, &options.with_font(None)),
            ParseNode::VPhantom(body) => {
                let body = self.group(body, &options.with_phantom())?;
                let inner = self.wrap(&["katex-inner"], body, None);
                let fix = self.empty_span(&["katex-fix"]);
                let children = bump_vec![in self.arena; inner, fix];
                Ok(Node::span(
                    self.arena,
                    &["mord", "rlap"],
                    children,
                    Some(options),
                ))
            }
            ParseNode::Overline(body) => self.overline(body, options),
            ParseNode::Underline(body) => self.underline(body, options),
            ParseNode::VCenter(body) => {
                let body = self.group(body, options)?;
                let axis_height = options.metrics().axis_height;
                let shift = 0.5 * ((body.height - axis_height) - (body.depth + axis_height));
                Ok(self.shifted(body, shift))
            }
            ParseNode::RaiseBox { body, dy } => {
                let body = self.group(body, options)?;
                Ok(self.shifted(body, -self.em_size(*dy, options)))
            }
            ParseNode::ReflectBox(body) => {
                let body = self.group(body, options)?;
                Ok(self.wrap(&["mord", "reflectbox"], body, Some(options)))
            }
            ParseNode::Lap { body, alignment } => self.lap(body, *alignment, options),
            ParseNode::Smash {
                body,
                height,
                depth,
            } => self.smash(body, *height, *depth, options),
            ParseNode::PoorMansBold { body, class } => {
                let node = self.real_group(&[class_name(*class)], body, options)?;
                node.set_style("text-shadow", Value::Str("0.02em 0.01em 0.04px"));
                Ok(node)
            }
            ParseNode::Rule(rule) => Ok(self.rule(rule, options)),
            ParseNode::LineBreak { new_line, size } => {
                let node = self.empty_span(&["mspace"]);
                node.apply(options);
                if *new_line {
                    node.classes.push("katex-newline");
                    if let Some(size) = size {
                        node.set_em("margin-top", self.em_size(*size, options));
                    }
                }
                Ok(node)
            }
            ParseNode::Href { href, body } => {
                let children = self.expression(body, options, GroupKind::Partial)?;
                let node = Node::span(self.arena, &[], children, Some(options));
                if let Kind::Span { tag, .. } = &mut node.kind {
                    *tag = "a";
                }
                node.set_attributes(self.arena.alloc([("href", *href)]));
                Ok(node)
            }
            ParseNode::Html { attributes, body } => self.html(attributes, body, options),
            ParseNode::IncludeGraphics(image) => Ok(self.image(image, options)),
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
            ParseNode::Array(array) => self.array(array, options),
            ParseNode::Accent(accent) => self.accent(accent, options),
            ParseNode::AccentUnder { label, base } => self.accent_under(label, base, options),
            ParseNode::XArrow { label, body, below } => self.arrow(label, *body, *below, options),
            ParseNode::HorizBrace {
                label,
                base,
                is_over,
            } => self.brace(label, base, *is_over, (None, None), options),
            ParseNode::Enclose { body, kind } => self.enclosure(body, kind, options),
            ParseNode::CdLabel { side, label } => self.cd_label(*side, label, options),
            ParseNode::CdVertArrow(arrow) => {
                let node = self.group(arrow, options)?;
                let node = self.unwrap_fragment(node, options);
                node.classes.push("cd-vert-arrow");
                Ok(node)
            }
            ParseNode::Infix(_)
            | ParseNode::Internal
            | ParseNode::Right { .. }
            | ParseNode::End { .. }
            | ParseNode::Tag { .. }
            | ParseNode::ColorToken(_)
            | ParseNode::Raw(_)
            | ParseNode::Url(_)
            | ParseNode::Size { .. } => Err(unknown_group(node)),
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

    pub fn real_group(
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
                return Err(unknown_group(&ParseNode::Symbol(*symbol)));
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

    /// Move a node down.
    fn shifted(&self, node: NodeRef<'a>, shift: f64) -> NodeRef<'a> {
        self.vlist(Position::Shift(shift), [VItem::Elem(VElem::new(node))])
    }

    fn overline(
        &self,
        body: &ParseNode<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let body = self.group(body, &options.having_style(options.style.cramp()))?;
        let thickness = options.metrics().default_rule_thickness;
        let line = self.line("overline-line", thickness, options);
        let list = self.vlist(
            Position::Shift(0.0),
            [
                VItem::Elem(VElem::new(body)),
                VItem::Kern(3.0 * thickness),
                VItem::Elem(VElem::new(line)),
                VItem::Kern(thickness),
            ],
        );
        Ok(self.wrap(&["mord", "katex-overline"], list, Some(options)))
    }

    fn underline(
        &self,
        body: &ParseNode<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let body = self.group(body, options)?;
        let thickness = options.metrics().default_rule_thickness;
        let line = self.line("underline-line", thickness, options);
        let list = self.vlist(
            Position::Top(body.height),
            [
                VItem::Kern(thickness),
                VItem::Elem(VElem::new(line)),
                VItem::Kern(3.0 * thickness),
                VItem::Elem(VElem::new(body)),
            ],
        );
        Ok(self.wrap(&["mord", "katex-underline"], list, Some(options)))
    }

    /// Build a node without width.
    fn lap(
        &self,
        body: &ParseNode<'a>,
        alignment: Lap,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let body = self.group(body, options)?;
        let (class, inner) = match alignment {
            Lap::Left => ("llap", self.wrap(&["katex-inner"], body, None)),
            Lap::Right => ("rlap", self.wrap(&["katex-inner"], body, None)),
            Lap::Center => {
                // The CSS rule that centers needs one more span.
                let body = self.wrap(&[], body, None);
                ("clap", self.wrap(&["katex-inner"], body, Some(options)))
            }
        };
        let strut = self.empty_span(&["katex-strut"]);
        set_strut_size(strut, inner.height, inner.depth);
        let fix = self.empty_span(&["katex-fix"]);
        let children = bump_vec![in self.arena; strut, inner, fix];
        let node = Node::span(self.arena, &[class], children, Some(options));
        let node = self.wrap(&["katex-thinbox"], node, Some(options));
        Ok(self.wrap(&["mord", "katex-vbox"], node, Some(options)))
    }

    /// Build a node without height, depth, or both.
    fn smash(
        &self,
        body: &ParseNode<'a>,
        height: bool,
        depth: bool,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let node = self.wrap(&[], self.group(body, options)?, None);
        if height {
            node.height = 0.0;
        }
        if depth {
            node.depth = 0.0;
        }
        Ok(match (height, depth) {
            (false, false) => node,
            (true, true) => self.wrap(&["mord", "katex-smash"], node, Some(options)),
            // A list hides the line height from the browser.
            _ => self.wrap(&["mord"], self.shifted(node, 0.0), Some(options)),
        })
    }

    fn rule(&self, rule: &Rule, options: &Options<'a>) -> NodeRef<'a> {
        let width = self.em_size(rule.width, options);
        let height = self.em_size(rule.height, options);
        let shift = rule.shift.map_or(0.0, |shift| self.em_size(shift, options));
        let node = self.empty_span(&["mord", "katex-rule"]);
        node.apply(options);
        node.set_em("border-right-width", width);
        node.set_em("border-top-width", height);
        node.set_em("bottom", shift);
        node.height = height + shift;
        node.depth = -shift;
        // Makes the browser reserve enough space above the baseline.
        node.max_font_size = height * 1.125 * options.multiplier();
        node
    }

    /// Build nodes in a span with custom attributes.
    fn html(
        &self,
        attributes: &[(&'a str, &'a str)],
        body: Nodes<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let children = self.expression(body, options, GroupKind::Partial)?;
        let mut classes = bump_vec![in self.arena; "enclosing"];
        for (name, value) in attributes {
            if *name == "class" {
                let mut escaped = String::new();
                write_escaped(value, &mut escaped);
                classes.extend(self.arena.alloc_str(&escaped).split_whitespace());
            }
        }
        let node = Node::span(self.arena, &classes, children, Some(options));
        let mut others = BumpVec::with_capacity_in(attributes.len(), self.arena);
        for (name, value) in attributes {
            let is_forbidden =
                |c: char| c.is_whitespace() || c < ' ' || matches!(c, '"' | '\'' | '>' | '/' | '=');
            if name.contains(is_forbidden) {
                return Err(ParseError::new(format!("Invalid attribute name '{name}'")));
            }
            if *name != "class" {
                others.push((*name, *value));
            }
        }
        node.set_attributes(others.into_bump_slice());
        Ok(node)
    }

    fn image(&self, image: &IncludeGraphics<'a>, options: &Options<'a>) -> NodeRef<'a> {
        let size = |size: Measurement| {
            let is_set = size.number > 0.0;
            is_set.then(|| self.em_size(size, options))
        };
        let height = self.em_size(image.height, options);
        let depth = size(image.total_height).map_or(0.0, |total| total - height);
        let width = size(image.width).unwrap_or(0.0);
        let kind = Kind::Image {
            src: image.src,
            alt: image.alt,
        };
        let node = Node::new(self.arena, kind, &["mord"]);
        node.set_em("height", height + depth);
        if width > 0.0 {
            node.set_em("width", width);
        }
        if depth > 0.0 {
            node.set_em("vertical-align", -depth);
        }
        node.height = height;
        node.depth = depth;
        node
    }

    /// Superscript and subscript, placed by rule 18 of appendix G of the TeXbook.
    pub fn sup_sub(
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
        let is_symbol = matches!(base.kind, Kind::Symbol(_))
            || matches!(base_node, Some(ParseNode::Op(op)) if op.has_oval());
        let margin_left = is_symbol.then_some(-base.italic);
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

fn unknown_group(node: &ParseNode) -> ParseError {
    let name = node.type_name();
    ParseError::new(format!("Got group of unknown type: '{name}'"))
}

fn class_name(class: MathClass) -> &'static str {
    match class {
        MathClass::Ord => "mord",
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
