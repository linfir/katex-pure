//! Delimiters of any size. Port of KaTeX's `delimiter.ts` and `delimsizing.ts`.
//!
//! A delimiter is, by increasing size, a normal character in one of three styles,
//! a character of one of the four size fonts, or a stack of pieces.

use bumpalo::collections::Vec as BumpVec;

use super::{
    Builder,
    css::Value,
    expression::GroupKind,
    node::{Middle, Node, NodeRef},
    options::{MathStyle, Options},
    svg::{Svg, TallDelim, fixed_path, inner_path, sqrt_path, tall_delim_path},
    symbols::find_metrics,
    vlist::{Position, VElem, VItem},
};
use crate::{
    data::{CharMetrics, Font, Mode},
    error::ParseError,
    parse_node::LeftRight,
};

/// How to draw a delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Small(MathStyle),
    /// In the size font of this number.
    Large(u8),
    Stacked,
}

/// Shapes that a delimiter can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shapes {
    /// Small and large.
    NeverStacked,
    /// Small and stacked.
    NeverLarge,
    All,
}

/// Height of the characters of each size font.
const LARGE_HEIGHTS: [f64; 4] = [1.2, 1.8, 2.4, 3.0];
const SIZE_FONTS: [Font; 4] = [
    Font::Size1Regular,
    Font::Size2Regular,
    Font::Size3Regular,
    Font::Size4Regular,
];
const SIZE_CLASSES: [&str; 4] = ["size1", "size2", "size3", "size4"];

/// Overlap between the pieces of a stack.
const LAP: f64 = 0.008;

/// The image of a square root.
#[derive(Debug)]
pub struct Surd<'a> {
    pub node: NodeRef<'a>,
    /// Space that the content must leave on its left.
    pub advance_width: f64,
    /// Thickness of its line.
    pub line_width: f64,
}

impl<'a> Builder<'a> {
    /// An invisible delimiter, which still takes some space.
    pub fn null_delim(&self, options: &Options<'a>, class: &'static str) -> NodeRef<'a> {
        let node = self.empty_span(&[]);
        if !class.is_empty() {
            node.classes.push(class);
        }
        node.classes.push("nulldelimiter");
        node.classes
            .extend_from_slice(options.base_sizing_classes());
        node
    }

    /// Build a delimiter for `\big` (1) to `\Bigg` (4).
    pub fn sized_delim(
        &self,
        delim: &'a str,
        size: u8,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> Result<NodeRef<'a>, ParseError> {
        let delim = normalize(delim);
        match shapes_of(delim) {
            Some(Shapes::NeverLarge) => {
                let height = LARGE_HEIGHTS[usize::from(size) - 1];
                self.stacked_delim(delim, height, false, options, classes)
            }
            Some(_) => self.large_delim(delim, size, false, options, classes),
            None => Err(ParseError::new(format!("Illegal delimiter: '{delim}'"))),
        }
    }

    /// Build a delimiter at least as high as `height`, centered on the axis.
    pub fn centered_delim(
        &self,
        delim: &'a str,
        height: f64,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> Result<NodeRef<'a>, ParseError> {
        let delim = normalize(delim);
        let shapes = shapes_of(delim).unwrap_or(Shapes::NeverLarge);
        match find_shape(delim, height, shapes, options)? {
            Shape::Small(style) => {
                let symbol = self.symbol(delim, Font::MainRegular, Mode::Math, options, &[])?;
                let node = self.delim_in_style(symbol, style, options, classes);
                center(node, style, options);
                Ok(node)
            }
            Shape::Large(size) => self.large_delim(delim, size, true, options, classes),
            Shape::Stacked => self.stacked_delim(delim, height, true, options, classes),
        }
    }

    /// Build a delimiter for a content of the given dimensions.
    fn left_right_delim(
        &self,
        delim: &'a str,
        height: f64,
        depth: f64,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> Result<NodeRef<'a>, ParseError> {
        let metrics = options.metrics();
        let axis_height = metrics.axis_height * options.multiplier();
        // Values of \delimiterfactor and \delimitershortfall in TeX.
        let factor = 901.0;
        let shortfall = 5.0 / metrics.pt_per_em;
        let distance = (height - axis_height).max(depth + axis_height);
        let total = (distance / 500.0 * factor).max(2.0 * distance - shortfall);
        self.centered_delim(delim, total, options, classes)
    }

    pub fn left_right(
        &self,
        group: &LeftRight<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let inner = self.expression(group.body, options, GroupKind::Delimited)?;
        let (mut height, mut depth) = (0.0, 0.0);
        for node in inner.iter().filter(|node| node.middle.is_none()) {
            height = node.height.max(height);
            depth = node.depth.max(depth);
        }
        // Delimiters have the same size in all styles.
        height *= options.multiplier();
        depth *= options.multiplier();

        let build = |delim, options: &Options<'a>, class| match delim {
            "." => Ok(self.null_delim(options, class)),
            _ => self.left_right_delim(delim, height, depth, options, &[class]),
        };
        let mut children = BumpVec::with_capacity_in(inner.len() + 2, self.arena);
        children.push(build(group.left, options, "mopen")?);
        for node in inner {
            children.push(match node.middle {
                Some(middle) => {
                    let new =
                        self.left_right_delim(middle.delim, height, depth, &middle.options, &[])?;
                    new.glue.set(node.glue.get());
                    new
                }
                None => node,
            });
        }
        let right = match group.right_color {
            Some(color) if group.right != "." => {
                build(group.right, &options.with_color(color), "mclose")?
            }
            _ => build(group.right, options, "mclose")?,
        };
        children.push(right);
        Ok(Node::span(self.arena, &["minner"], children, Some(options)))
    }

    pub fn middle(&self, delim: &'a str, options: &Options<'a>) -> Result<NodeRef<'a>, ParseError> {
        if delim == "." {
            return Ok(self.null_delim(options, ""));
        }
        let node = self.sized_delim(delim, 1, options, &[])?;
        node.middle = Some(self.arena.alloc(Middle {
            delim,
            options: *options,
        }));
        Ok(node)
    }

    /// Wrap a delimiter that is in the given style of `\normalsize`.
    fn delim_in_style(
        &self,
        delim: NodeRef<'a>,
        style: MathStyle,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> NodeRef<'a> {
        let new_options = options.having_base_style(style);
        let mut all_classes = BumpVec::with_capacity_in(classes.len() + 3, self.arena);
        all_classes.extend_from_slice(classes);
        all_classes.extend_from_slice(new_options.sizing_classes(options));
        let node = self.wrap(&all_classes, delim, Some(options));
        let ratio = new_options.multiplier() / options.multiplier();
        node.height *= ratio;
        node.depth *= ratio;
        node.max_font_size = new_options.multiplier();
        node
    }

    fn large_delim(
        &self,
        delim: &'a str,
        size: u8,
        is_centered: bool,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> Result<NodeRef<'a>, ParseError> {
        let i = usize::from(size) - 1;
        let symbol = self.symbol(delim, SIZE_FONTS[i], Mode::Math, options, &[])?;
        let inner = self.wrap(&["delimsizing", SIZE_CLASSES[i]], symbol, Some(options));
        let node = self.delim_in_style(inner, MathStyle::TEXT, options, classes);
        if is_centered {
            center(node, MathStyle::TEXT, options);
        }
        Ok(node)
    }

    fn stacked_delim(
        &self,
        delim: &'a str,
        height: f64,
        is_centered: bool,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> Result<NodeRef<'a>, ParseError> {
        let stack = Stack::new(delim);
        let font = stack.font;
        let total = |piece| -> Result<f64, ParseError> {
            let metrics = delim_metrics(piece, font)?;
            Ok(metrics.height + metrics.depth)
        };
        let top = total(stack.top)?;
        let repeat = total(stack.repeat)?;
        let bottom = total(stack.bottom)?;
        let (middle, factor) = match stack.middle {
            // Repeat as much on both sides of the middle.
            Some(middle) => (total(middle)?, 2.0),
            None => (0.0, 1.0),
        };
        let min_height = top + bottom + middle;
        let count = ((height - min_height) / (factor * repeat)).ceil().max(0.0);
        let real_height = min_height + count * factor * repeat;

        let mut axis_height = options.metrics().axis_height;
        if is_centered {
            axis_height *= options.multiplier();
        }
        let depth = real_height / 2.0 - axis_height;

        let mut items = BumpVec::with_capacity_in(9, self.arena);
        if let Some((tall, width)) = stack.tall {
            let straight = thousandths(real_height - top - bottom);
            let view_height = thousandths(real_height) as f64;
            let height = view_height / 1000.0;
            let svg = Svg {
                width: Value::Em(width / 1000.0),
                height,
                has_fixed_width: false,
                view_width: width,
                view_height,
                aspect_ratio: None,
                path: tall_delim_path(self.arena, tall, straight),
            };
            let node = self.svg_span(&[], svg, options);
            node.height = height;
            node.set_em("width", width / 1000.0);
            node.set_em("height", height);
            items.push(VItem::Elem(VElem::new(node)));
        } else {
            let straight = (real_height - top - bottom - middle) / factor + 2.0 * LAP;
            let glyph = |piece| self.delim_piece(piece, font, options);
            let inner = || self.delim_inner(stack.repeat, straight, options);
            items.push(glyph(stack.bottom)?);
            items.push(VItem::Kern(-LAP));
            items.push(inner()?);
            items.push(VItem::Kern(-LAP));
            if let Some(middle) = stack.middle {
                items.push(glyph(middle)?);
                items.push(VItem::Kern(-LAP));
                items.push(inner()?);
                items.push(VItem::Kern(-LAP));
            }
            items.push(glyph(stack.top)?);
        }

        let list = self.vlist(Position::Bottom(depth), items);
        let new_options = options.having_base_style(MathStyle::TEXT);
        let node = self.wrap(&["delimsizing", "mult"], list, Some(&new_options));
        Ok(self.delim_in_style(node, MathStyle::TEXT, options, classes))
    }

    /// An end or the middle of a stack.
    fn delim_piece(
        &self,
        piece: &'a str,
        font: Font,
        options: &Options<'a>,
    ) -> Result<VItem<'a>, ParseError> {
        let class = if font == Font::Size1Regular {
            "delim-size1"
        } else {
            "delim-size4"
        };
        let symbol = self.symbol(piece, font, Mode::Math, options, &[])?;
        let node = self.wrap(&[], symbol, None);
        let node = self.wrap(&["delimsizinginner", class], node, None);
        Ok(VItem::Elem(VElem::new(node)))
    }

    /// The part of a stack that is as long as needed.
    fn delim_inner(
        &self,
        piece: &'a str,
        height: f64,
        options: &Options<'a>,
    ) -> Result<VItem<'a>, ParseError> {
        let width = delim_metrics(piece, Font::Size4Regular)
            .or_else(|_| delim_metrics(piece, Font::Size1Regular))?
            .width;
        let c = piece.chars().next().expect("a piece is a character");
        let view_height = thousandths(height);
        let svg = Svg {
            width: Value::Em(width),
            height,
            has_fixed_width: true,
            view_width: 1000.0 * width,
            view_height: view_height as f64,
            aspect_ratio: Some("xMinYMin"),
            path: inner_path(self.arena, c, view_height),
        };
        let node = self.svg_span(&[], svg, options);
        node.height = height;
        node.set_em("height", height);
        node.set_em("width", width);
        Ok(VItem::Elem(VElem::new(node)))
    }

    /// Build the image of a square root at least as high as `height`.
    pub fn surd(&self, height: f64, options: &Options<'a>) -> Result<Surd<'a>, ParseError> {
        /// Space above the line, so that it is not cropped.
        const PADDING: f64 = 0.08;

        let base_options = options.having_base_sizing();
        let mut multiplier = base_options.multiplier();
        let wanted = height * multiplier;
        let shape = find_shape("\\surd", wanted, Shapes::All, &base_options)?;
        let (tex_height, span_height, view_height, path, min_width, advance_width) = match shape {
            Shape::Small(_) => {
                if height < 1.0 {
                    multiplier = 1.0;
                } else if height < 1.4 {
                    multiplier = 0.7;
                }
                (
                    1.0 / multiplier,
                    (1.0 + PADDING) / multiplier,
                    1080.0,
                    fixed_path("sqrtMain"),
                    0.853,
                    0.833 / multiplier,
                )
            }
            Shape::Large(size) => {
                let i = usize::from(size) - 1;
                let names = ["sqrtSize1", "sqrtSize2", "sqrtSize3", "sqrtSize4"];
                (
                    LARGE_HEIGHTS[i] / multiplier,
                    (LARGE_HEIGHTS[i] + PADDING) / multiplier,
                    1080.0 * LARGE_HEIGHTS[i],
                    fixed_path(names[i]),
                    1.02,
                    1.0 / multiplier,
                )
            }
            Shape::Stacked => {
                let view_height = (1000.0 * height).floor() + 80.0;
                (
                    height,
                    height + PADDING,
                    view_height,
                    sqrt_path(self.arena, view_height),
                    0.742,
                    1.056,
                )
            }
        };
        let svg = Svg {
            width: Value::Str("400em"),
            height: span_height,
            has_fixed_width: false,
            view_width: 400_000.0,
            view_height,
            aspect_ratio: Some("xMinYMin slice"),
            path,
        };
        let node = self.svg_span(&["hide-tail"], svg, options);
        node.set_em("min-width", min_width);
        node.height = tex_height;
        node.set_em("height", span_height);
        Ok(Surd {
            node,
            advance_width,
            line_width: options.metrics().sqrt_rule_thickness * multiplier,
        })
    }
}

/// Pieces of a stacked delimiter.
#[derive(Clone, Copy, Debug)]
struct Stack<'a> {
    top: &'a str,
    middle: Option<&'a str>,
    repeat: &'a str,
    bottom: &'a str,
    font: Font,
    /// Single path that replaces the pieces, and its width in thousandths of an em.
    tall: Option<(TallDelim, f64)>,
}

impl<'a> Stack<'a> {
    fn new(delim: &'a str) -> Self {
        let small = |top, repeat, bottom| Stack {
            top,
            middle: None,
            repeat,
            bottom,
            font: Font::Size1Regular,
            tall: None,
        };
        let large = |top, repeat, bottom| Stack {
            font: Font::Size4Regular,
            ..small(top, repeat, bottom)
        };
        let tall = |stack, tall, width| Stack {
            tall: Some((tall, width)),
            ..stack
        };
        let brace = |top, middle, bottom| Stack {
            middle: Some(middle),
            ..large(top, "\u{23aa}", bottom)
        };
        match delim {
            "\\uparrow" => small(delim, "\u{23d0}", "\u{23d0}"),
            "\\Uparrow" => small(delim, "\u{2016}", "\u{2016}"),
            "\\downarrow" => small("\u{23d0}", "\u{23d0}", delim),
            "\\Downarrow" => small("\u{2016}", "\u{2016}", delim),
            "\\updownarrow" => small("\\uparrow", "\u{23d0}", "\\downarrow"),
            "\\Updownarrow" => small("\\Uparrow", "\u{2016}", "\\Downarrow"),
            "|" | "\\lvert" | "\\rvert" | "\\vert" => {
                tall(small(delim, "\u{2223}", delim), TallDelim::Vert, 333.0)
            }
            "\\|" | "\\lVert" | "\\rVert" | "\\Vert" => tall(
                small(delim, "\u{2225}", delim),
                TallDelim::DoubleVert,
                556.0,
            ),
            "[" | "\\lbrack" => tall(
                large("\u{23a1}", "\u{23a2}", "\u{23a3}"),
                TallDelim::LeftBracket,
                667.0,
            ),
            "]" | "\\rbrack" => tall(
                large("\u{23a4}", "\u{23a5}", "\u{23a6}"),
                TallDelim::RightBracket,
                667.0,
            ),
            "\\lfloor" | "\u{230a}" => tall(
                large("\u{23a2}", "\u{23a2}", "\u{23a3}"),
                TallDelim::LeftFloor,
                667.0,
            ),
            "\\lceil" | "\u{2308}" => tall(
                large("\u{23a1}", "\u{23a2}", "\u{23a2}"),
                TallDelim::LeftCeil,
                667.0,
            ),
            "\\rfloor" | "\u{230b}" => tall(
                large("\u{23a5}", "\u{23a5}", "\u{23a6}"),
                TallDelim::RightFloor,
                667.0,
            ),
            "\\rceil" | "\u{2309}" => tall(
                large("\u{23a4}", "\u{23a5}", "\u{23a5}"),
                TallDelim::RightCeil,
                667.0,
            ),
            "(" | "\\lparen" => tall(
                large("\u{239b}", "\u{239c}", "\u{239d}"),
                TallDelim::LeftParen,
                875.0,
            ),
            ")" | "\\rparen" => tall(
                large("\u{239e}", "\u{239f}", "\u{23a0}"),
                TallDelim::RightParen,
                875.0,
            ),
            "\\{" | "\\lbrace" => brace("\u{23a7}", "\u{23a8}", "\u{23a9}"),
            "\\}" | "\\rbrace" => brace("\u{23ab}", "\u{23ac}", "\u{23ad}"),
            "\\lgroup" | "\u{27ee}" => large("\u{23a7}", "\u{23aa}", "\u{23a9}"),
            "\\rgroup" | "\u{27ef}" => large("\u{23ab}", "\u{23aa}", "\u{23ad}"),
            "\\lmoustache" | "\u{23b0}" => large("\u{23a7}", "\u{23aa}", "\u{23ad}"),
            "\\rmoustache" | "\u{23b1}" => large("\u{23ab}", "\u{23aa}", "\u{23a9}"),
            _ => small(delim, delim, delim),
        }
    }
}

fn normalize(delim: &str) -> &str {
    match delim {
        "<" | "\\lt" | "\u{27e8}" => "\\langle",
        ">" | "\\gt" | "\u{27e9}" => "\\rangle",
        _ => delim,
    }
}

fn shapes_of(delim: &str) -> Option<Shapes> {
    Some(match delim {
        "(" | "\\lparen" | ")" | "\\rparen" | "[" | "\\lbrack" | "]" | "\\rbrack" | "\\{"
        | "\\lbrace" | "\\}" | "\\rbrace" | "\\lfloor" | "\\rfloor" | "\u{230a}" | "\u{230b}"
        | "\\lceil" | "\\rceil" | "\u{2308}" | "\u{2309}" | "\\surd" => Shapes::All,
        "\\uparrow" | "\\downarrow" | "\\updownarrow" | "\\Uparrow" | "\\Downarrow"
        | "\\Updownarrow" | "|" | "\\|" | "\\vert" | "\\Vert" | "\\lvert" | "\\rvert"
        | "\\lVert" | "\\rVert" | "\\lgroup" | "\\rgroup" | "\u{27ee}" | "\u{27ef}"
        | "\\lmoustache" | "\\rmoustache" | "\u{23b0}" | "\u{23b1}" => Shapes::NeverLarge,
        "\\langle" | "\\rangle" | "/" | "\\backslash" => Shapes::NeverStacked,
        _ => return None,
    })
}

/// Find the first shape higher than `height`, or else the last one.
fn find_shape(
    delim: &str,
    height: f64,
    shapes: Shapes,
    options: &Options,
) -> Result<Shape, ParseError> {
    let styles = [MathStyle::SCRIPT_SCRIPT, MathStyle::SCRIPT, MathStyle::TEXT];
    // Not smaller than the current style.
    let start = usize::from(3 - options.style.level.max(1));
    let metrics = delim_metrics(delim, Font::MainRegular)?;
    for style in &styles[start..] {
        let multiplier = options.having_base_style(*style).multiplier();
        if (metrics.height + metrics.depth) * multiplier > height {
            return Ok(Shape::Small(*style));
        }
    }
    if shapes != Shapes::NeverLarge {
        for (size, font) in (1..).zip(SIZE_FONTS) {
            let metrics = delim_metrics(delim, font)?;
            if metrics.height + metrics.depth > height {
                return Ok(Shape::Large(size));
            }
        }
    }
    Ok(match shapes {
        Shapes::NeverStacked => Shape::Large(4),
        _ => Shape::Stacked,
    })
}

fn delim_metrics(delim: &str, font: Font) -> Result<CharMetrics, ParseError> {
    find_metrics(delim, font, Mode::Math).ok_or_else(|| {
        let font = font.name();
        ParseError::new(format!("Unsupported symbol {delim} and font size {font}."))
    })
}

/// Center a delimiter in the given style on the axis.
fn center(node: &mut Node, style: MathStyle, options: &Options) {
    let new_options = options.having_base_style(style);
    let ratio = options.multiplier() / new_options.multiplier();
    let shift = (1.0 - ratio) * options.metrics().axis_height;
    node.classes.push("delimcenter");
    node.set_em("top", shift);
    node.height -= shift;
    node.depth += shift;
}

/// Convert ems to the units of paths, rounded like JavaScript's `Math.round`.
fn thousandths(x: f64) -> i64 {
    (1000.0 * x + 0.5).floor() as i64
}
