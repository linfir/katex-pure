//! What goes above, below or around a node: accents, arrows, braces and boxes.
//! From KaTeX's `accent.ts`, `accentunder.ts`, `arrow.ts`, `horizBrace.ts` and `enclose.ts`.

use bumpalo::{collections::Vec as BumpVec, vec as bump_vec};

use super::{
    Builder,
    css::{Value, write_em},
    node::{Kind, Node, NodeRef, Strikes},
    options::{MathStyle, Options},
    svg::{Svg, phase_path},
    vlist::{Position, VElem, VItem},
};
use crate::{
    data::Group,
    error::ParseError,
    parse_node::{Accent, Enclosure, ParseNode, Side, Symbol},
    units::{Measurement, Unit},
};

impl<'a> Builder<'a> {
    /// Rule 12 of appendix G of the TeXbook.
    pub fn accent(
        &self,
        accent: &Accent<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let body = self.group(&accent.base, &options.having_style(options.style.cramp()))?;
        // Follow the slant of a single character.
        let skew = if accent.is_shifty && accent.base.is_character_box() {
            base_skew(body)
        } else {
            0.0
        };

        let list = if accent.is_stretchy {
            let image = self.stretchy(accent.label, Some(&accent.base), options);
            let mut elem = VElem::svg(image);
            if skew > 0.0 {
                let mut width = String::from("calc(100% - ");
                write_em(2.0 * skew, &mut width);
                width.push(')');
                let width = Value::Str(self.arena.alloc_str(&width));
                elem.style = Some(bump_vec![in self.arena;
                    ("width", width),
                    ("margin-left", Value::Em(2.0 * skew)),
                ]);
            }
            let items = [VItem::Elem(VElem::new(body)), VItem::Elem(elem)];
            self.vlist(Position::Shift(0.0), items)
        } else {
            let is_below = accent.label == "\\c";
            let is_full = accent.label == "\\textcircled";
            let mut clearance = if is_below {
                body.height + body.depth
            } else {
                body.height.min(options.metrics().x_height)
            };
            let (glyph, width) = if accent.label == "\\vec" {
                // Browsers do not agree on where to draw the character.
                let width = 0.471;
                (self.static_svg("vec", width, 0.714, options), width)
            } else {
                let symbol = Symbol {
                    text: accent.label,
                    loc: None,
                    group: Group::Textord,
                    mode: accent.mode,
                };
                let glyph = self.ord(&symbol, options)?;
                glyph.italic = 0.0;
                let width = match &glyph.kind {
                    Kind::Symbol(symbol) => symbol.width,
                    _ => 0.0,
                };
                if is_below {
                    clearance += glyph.depth;
                }
                (glyph, width)
            };
            let glyph = self.wrap(&["accent-body"], glyph, None);
            if is_full {
                glyph.classes.push("accent-full");
                clearance = body.height;
                glyph.set_em("left", skew);
                glyph.set_style("top", Value::Str(".2em"));
            } else {
                // CSS makes the accent as if it had no width.
                glyph.set_em("left", skew - width / 2.0);
            }
            self.vlist(
                Position::Shift(0.0),
                [
                    VItem::Elem(VElem::new(body)),
                    VItem::Kern(-clearance),
                    VItem::Elem(VElem::new(glyph)),
                ],
            )
        };
        Ok(self.wrap(&["mord", "katex-accent"], list, Some(options)))
    }

    /// Build an accent on a single character with scripts.
    /// They are placed as if there was no accent.
    pub fn accent_with_scripts(
        &self,
        accent: &'a Accent<'a>,
        sup: Option<&'a ParseNode<'a>>,
        sub: Option<&'a ParseNode<'a>>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let node = self.sup_sub(Some(&accent.base), sup, sub, options)?;
        let accent = self.accent(accent, options)?;
        node.height = accent.height.max(node.height);
        node.classes[0] = "mord";
        if let Kind::Span { children, .. } = &mut node.kind {
            children[0] = accent;
        }
        Ok(node)
    }

    pub fn accent_under(
        &self,
        label: &str,
        base: &ParseNode<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let body = self.group(base, options)?;
        let image = self.stretchy(label, Some(base), options);
        let kern = if label == "\\utilde" { 0.12 } else { 0.0 };
        let list = self.vlist(
            Position::Top(body.height),
            [
                VItem::Elem(VElem::svg(image)),
                VItem::Kern(kern),
                VItem::Elem(VElem::new(body)),
            ],
        );
        Ok(self.wrap(&["mord", "accentunder"], list, Some(options)))
    }

    /// Build an arrow with a label above, and maybe one below.
    pub fn arrow(
        &self,
        label: &str,
        above: Option<&ParseNode<'a>>,
        below: Option<&ParseNode<'a>>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        /// Space between the arrow and its labels, 2 mu.
        const GAP: f64 = 0.111;

        let class = if label.starts_with("\\x") {
            "x-arrow-pad"
        } else {
            "cd-arrow-pad"
        };
        let build = |node, style| -> Result<NodeRef<'a>, ParseError> {
            let node = self.resized_group(node, &options.having_style(style), options)?;
            Ok(self.unwrap_fragment(node, options))
        };
        let above = match above {
            Some(node) => build(node, options.style.sup())?,
            None => self.empty_span(&[]),
        };
        above.classes.push(class);
        let below = below
            .map(|node| build(node, options.style.sub()))
            .transpose()?;

        let arrow = self.stretchy(label, None, options);
        let axis_height = options.metrics().axis_height;
        let arrow_shift = -axis_height + 0.5 * arrow.height;
        let mut above_shift = -axis_height - 0.5 * arrow.height - GAP;
        if above.depth > 0.25 || label == "\\xleftequilibrium" {
            above_shift -= above.depth;
        }
        let below = below.map(|node| {
            node.classes.push(class);
            let shift = -axis_height + node.height + 0.5 * arrow.height + GAP;
            (VElem::new(node), shift)
        });
        // Not from bottom to top, but the shifts put everything in place.
        let elems = [
            (VElem::new(above), above_shift),
            (VElem::svg(arrow), arrow_shift),
        ];
        let list = self.shifted_vlist(elems.into_iter().chain(below));
        Ok(self.wrap(&["mrel", "x-arrow"], list, Some(options)))
    }

    /// Build a brace over or under a node, with an optional script as its label.
    pub fn brace(
        &self,
        label: &str,
        base: &ParseNode<'a>,
        is_over: bool,
        (sup, sub): (Option<&ParseNode<'a>>, Option<&ParseNode<'a>>),
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        // Like KaTeX, ignore the subscript if there are both.
        let script = match (sup, sub) {
            (Some(sup), _) => Some((sup, options.style.sup())),
            (None, Some(sub)) => Some((sub, options.style.sub())),
            (None, None) => None,
        };
        let script = script
            .map(|(node, style)| self.resized_group(node, &options.having_style(style), options))
            .transpose()?;
        let body = self.group(base, &options.having_base_style(MathStyle::DISPLAY))?;
        let brace = self.stretchy(label, None, options);

        let stack = |inner: NodeRef<'a>, gap, outer: VElem<'a>| {
            let inner_depth = inner.depth;
            let inner = VItem::Elem(VElem::new(inner));
            if is_over {
                let items = [inner, VItem::Kern(gap), VItem::Elem(outer)];
                self.vlist(Position::Shift(0.0), items)
            } else {
                let depth = inner_depth + gap + outer.node.height + outer.node.depth;
                let items = [VItem::Elem(outer), VItem::Kern(gap), inner];
                self.vlist(Position::Bottom(depth), items)
            }
        };
        let classes = &["minner", if is_over { "mover" } else { "munder" }];
        let mut list = stack(body, 0.1, VElem::svg(brace));
        // In another list, since the label may be wider than the brace.
        if let Some(script) = script {
            let inner = self.wrap(classes, list, Some(options));
            list = stack(inner, 0.2, VElem::new(script));
        }
        Ok(self.wrap(classes, list, Some(options)))
    }

    /// Build a node with a box around it or lines over it.
    pub fn enclosure(
        &self,
        body: &ParseNode<'a>,
        kind: &Enclosure<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let inner = self.group(body, options)?;
        let inner = self.unwrap_fragment(inner, options);
        let (height, depth) = (inner.height, inner.depth);
        let is_character = body.is_character_box();
        let metrics = options.metrics();

        let frame = |class| {
            let node = self.empty_span(&["katex-stretchy", class]);
            node.apply(options);
            node
        };

        let (image, shift) = match *kind {
            Enclosure::Sout => {
                let node = self.empty_span(&["katex-stretchy", "katex-sout"]);
                node.height = metrics.default_rule_thickness / options.multiplier();
                (node, -0.5 * metrics.x_height)
            }
            Enclosure::Phase => {
                let size = |number, unit| self.em_size(Measurement { number, unit }, options);
                let line_width = size(0.6, Unit::Pt);
                let clearance = size(0.35, Unit::Ex);
                // \Huge and the like do not change the thickness of the line.
                let scale = options.multiplier() / options.having_base_sizing().multiplier();
                let angle_height = height + depth + line_width + clearance;
                inner.set_em("padding-left", angle_height / 2.0 + line_width);
                let view_height = (1000.0 * angle_height * scale).floor();
                let svg = Svg {
                    width: Value::Str("400em"),
                    height: view_height / 1000.0,
                    has_fixed_width: false,
                    view_width: 400_000.0,
                    view_height,
                    aspect_ratio: Some("xMinYMin slice"),
                    path: phase_path(self.arena, view_height),
                };
                let node = self.svg_span(&["hide-tail"], svg, options);
                node.set_em("height", angle_height);
                (node, depth + line_width + clearance)
            }
            Enclosure::Cancel | Enclosure::BCancel | Enclosure::XCancel => {
                if !is_character {
                    inner.classes.push("cancel-pad");
                }
                let padding = if is_character { 0.2 } else { 0.0 };
                let total = height + depth + padding + padding;
                let strikes = Strikes {
                    height: total,
                    is_down: !matches!(kind, Enclosure::Cancel),
                    is_up: !matches!(kind, Enclosure::BCancel),
                };
                let strikes = Node::new(self.arena, Kind::Strikes(strikes), &[]);
                let node = self.wrap(&[], strikes, Some(options));
                node.height = total;
                node.set_em("height", total);
                (node, depth + padding)
            }
            Enclosure::Angl => {
                inner.classes.push("anglpad");
                let thickness = metrics.default_rule_thickness;
                let bottom = (0.25 - depth).max(0.0);
                let node = frame("angl");
                node.height = height + depth + 4.0 * thickness + bottom;
                node.set_em("height", node.height);
                // The style sheet has the default thickness.
                if thickness != 0.049 {
                    node.set_em("border-top-width", thickness);
                    node.set_em("border-right-width", thickness);
                }
                (node, depth + bottom)
            }
            Enclosure::FBox | Enclosure::ColorBox { .. } | Enclosure::FColorBox { .. } => {
                inner.classes.push("boxpad");
                let (class, border) = match kind {
                    Enclosure::FBox => ("fbox", metrics.fboxrule),
                    Enclosure::ColorBox { .. } => ("colorbox", 0.0),
                    _ => ("fcolorbox", metrics.fboxrule),
                };
                let padding = metrics.fboxsep + border;
                let node = frame(class);
                node.height = height + depth + padding + padding;
                if matches!(kind, Enclosure::FBox)
                    && options.color.is_some()
                    && let Some(color) = options.css_color()
                {
                    node.set_style("border-color", Value::Str(color));
                }
                node.set_em("height", node.height);
                if !matches!(kind, Enclosure::ColorBox { .. }) {
                    node.set_style("border-style", Value::Str("solid"));
                    node.set_em("border-width", border);
                }
                (node, depth + padding)
            }
        };

        let background = match *kind {
            Enclosure::ColorBox { background } => Some((background, None)),
            Enclosure::FColorBox { border, background } => Some((background, Some(border))),
            _ => None,
        };
        let list = if let Some((background, border)) = background {
            image.set_style("background-color", Value::Str(background));
            if let Some(border) = border {
                image.set_style("border-color", Value::Str(border));
            }
            self.shifted_vlist([(VElem::new(image), shift), (VElem::new(inner), 0.0)])
        } else {
            let image = match kind {
                Enclosure::Sout | Enclosure::Angl | Enclosure::FBox => VElem::new(image),
                _ => VElem::svg(image),
            };
            self.shifted_vlist([(VElem::new(inner), 0.0), (image, shift)])
        };

        let mut classes = BumpVec::with_capacity_in(2, self.arena);
        classes.push("mord");
        if matches!(
            kind,
            Enclosure::Cancel | Enclosure::BCancel | Enclosure::XCancel
        ) {
            // The lines do not take any space.
            list.height = height;
            list.depth = depth;
            if !is_character {
                classes.push("cancel-lap");
            }
        }
        Ok(self.wrap(&classes, list, Some(options)))
    }

    /// Build the label of a vertical arrow in a `CD` environment.
    pub fn cd_label(
        &self,
        side: Side,
        label: &ParseNode<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let label_options = options.having_style(options.style.sup());
        let node = self.resized_group(label, &label_options, options)?;
        let node = self.unwrap_fragment(node, options);
        node.classes.push(match side {
            Side::Left => "cd-label-left",
            Side::Right => "cd-label-right",
        });
        node.set_em("bottom", 0.8 - node.depth);
        // Only the arrow counts.
        node.height = 0.0;
        node.depth = 0.0;
        Ok(node)
    }
}

/// Skew of the only symbol in a node.
fn base_skew(node: &Node) -> f64 {
    match (&node.kind, node.children()) {
        (Kind::Symbol(symbol), _) => symbol.skew,
        (_, [child]) => base_skew(child),
        _ => 0.0,
    }
}
