//! Symbols and their fonts, from KaTeX's `buildCommon.ts` and `wide-character.ts`.

use bumpalo::collections::{String as BumpString, Vec as BumpVec};

use super::{
    Builder,
    node::{Children, Kind, Node, NodeRef},
    options::{Options, TextFamily, TextShape, TextWeight},
};
use crate::{
    data::{self, CharMetrics, Font, Group, Mode, SymbolFont},
    error::ParseError,
    parse_node::{self, MathFont},
};

impl<'a> Builder<'a> {
    /// Build a symbol in the given font.
    pub fn symbol(
        &self,
        text: &'a str,
        font: Font,
        mode: Mode,
        options: &Options<'a>,
        classes: &[&'a str],
    ) -> Result<NodeRef<'a>, ParseError> {
        let metrics = find_metrics(text, font, mode);
        let text = match data::find_symbol(mode, text).and_then(|symbol| symbol.replace) {
            Some(c) => self.arena.alloc_str(c.encode_utf8(&mut [0; 4])),
            None => text,
        };
        let node = Node::symbol(self.arena, text, classes);
        match metrics {
            Some(metrics) => {
                node.height = metrics.height;
                node.depth = metrics.depth;
                let has_italic = mode == Mode::Math && options.font != Some(MathFont::It);
                if let Kind::Symbol(symbol) = &mut node.kind {
                    symbol.italic = if has_italic { metrics.italic } else { 0.0 };
                    symbol.skew = metrics.skew;
                    symbol.width = metrics.width;
                }
            }
            None => {
                let mode = match mode {
                    Mode::Math => "math",
                    Mode::Text => "text",
                };
                self.strict.report(
                    "symbolNotInFont",
                    &format!(
                        "No character metrics for '{text}' in style '{}' and mode '{mode}'",
                        font.name()
                    ),
                    None,
                )?;
            }
        }
        node.max_font_size = options.multiplier();
        node.apply(options);
        Ok(node)
    }

    /// Build a symbol in the font given by the symbol table.
    pub fn math_symbol(
        &self,
        text: &'a str,
        mode: Mode,
        options: &Options<'a>,
        class: Option<&'static str>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let is_bold = options.font == Some(MathFont::BoldSymbol);
        let symbol = data::find_symbol(mode, text);
        let (font, font_class) = if is_bold && find_metrics(text, Font::MainBold, mode).is_some() {
            (Font::MainBold, Some("mathbf"))
        } else if symbol.is_some_and(|symbol| symbol.font == SymbolFont::Ams) {
            (Font::AmsRegular, Some("amsrm"))
        } else {
            (Font::MainRegular, None)
        };
        let mut classes = BumpVec::with_capacity_in(2, self.arena);
        classes.extend(class.into_iter().chain(font_class));
        self.symbol(text, font, mode, options, &classes)
    }

    /// Build an ordinary symbol, in the current font.
    pub fn ord(
        &self,
        symbol: &parse_node::Symbol<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let (text, mode) = (symbol.text, symbol.mode);
        let is_mathord = symbol.group == Group::Mathord;

        if let Some(font) = wide_font(text)? {
            let class = match mode {
                Mode::Math => font.math_class,
                Mode::Text => font.text_class,
            };
            return self.symbol(text, font.font, mode, options, &["mord", class]);
        }

        let math_font = options.font.map(|font| match font {
            MathFont::BoldSymbol
                if !is_mathord || find_metrics(text, Font::MathBoldItalic, mode).is_none() =>
            {
                (Font::MainBold, "mathbf")
            }
            _ => find_math_font(font),
        });
        let chosen = match (math_font, options.family) {
            (Some((font, class)), _) => Some((font, [Some(class), None, None])),
            (None, Some(family)) if mode == Mode::Text => Some((
                text_font(family, options),
                [
                    Some(family_class(family)),
                    options.weight.map(weight_class),
                    options.shape.map(shape_class),
                ],
            )),
            _ => None,
        };
        if let Some((font, classes)) = chosen {
            let classes = self.ord_classes(classes);
            if find_metrics(text, font, mode).is_some() {
                return self.symbol(text, font, mode, options, &classes);
            }
            let is_ligature = matches!(text, "--" | "---" | "``" | "''");
            if is_ligature && font == Font::TypewriterRegular {
                let mut parts = BumpVec::new_in(self.arena);
                for i in 0..text.len() {
                    parts.push(self.symbol(&text[i..=i], font, mode, options, &classes)?);
                }
                return Ok(Node::fragment(self.arena, parts));
            }
        }

        if is_mathord {
            let classes = &["mord", "mathnormal"];
            return self.symbol(text, Font::MathItalic, mode, options, classes);
        }
        let weight = options.weight.map(weight_class);
        let shape = options.shape.map(shape_class);
        let is_ams =
            data::find_symbol(mode, text).is_some_and(|symbol| symbol.font == SymbolFont::Ams);
        if is_ams {
            // KaTeX fails if the text is bold or italic, since there is no such font.
            let classes = self.ord_classes([Some("amsrm"), weight, shape]);
            self.symbol(text, Font::AmsRegular, mode, options, &classes)
        } else {
            let font = text_font(TextFamily::Roman, options);
            let classes = self.ord_classes([weight, shape, None]);
            self.symbol(text, font, mode, options, &classes)
        }
    }

    fn ord_classes(&self, classes: [Option<&'static str>; 3]) -> BumpVec<'a, &'a str> {
        let mut list = BumpVec::with_capacity_in(4, self.arena);
        list.push("mord");
        list.extend(classes.into_iter().flatten());
        list
    }

    /// Merge consecutive symbols that look the same.
    pub fn combine_symbols(&self, nodes: &mut Children<'a>) {
        let old = std::mem::replace(nodes, BumpVec::with_capacity_in(nodes.len(), self.arena));
        let mut merged: Option<BumpString> = None;
        let finish = |nodes: &mut Children<'a>, merged: &mut Option<BumpString<'a>>| {
            if let (Some(text), Some(last)) = (merged.take(), nodes.last_mut())
                && let Kind::Symbol(symbol) = &mut last.kind
            {
                symbol.text = text.into_bump_str();
            }
        };
        for next in old {
            if let Some(prev) = nodes.last_mut()
                && can_combine(prev, next)
                && let (Kind::Symbol(prev_symbol), Kind::Symbol(symbol)) =
                    (&mut prev.kind, &next.kind)
            {
                merged
                    .get_or_insert_with(|| BumpString::from_str_in(prev_symbol.text, self.arena))
                    .push_str(symbol.text);
                prev_symbol.italic = symbol.italic;
                prev.height = prev.height.max(next.height);
                prev.depth = prev.depth.max(next.depth);
            } else {
                finish(nodes, &mut merged);
                nodes.push(next);
            }
        }
        finish(nodes, &mut merged);
    }
}

fn can_combine(prev: &Node, next: &Node) -> bool {
    let (Kind::Symbol(a), Kind::Symbol(b)) = (&prev.kind, &next.kind) else {
        return false;
    };
    prev.classes == next.classes
        && a.skew == b.skew
        && prev.max_font_size == next.max_font_size
        && (a.italic == 0.0 || !prev.has_class("mathnormal"))
        // Keep the space around operators.
        // KaTeX also does it for "mord", but in a list that always has other classes, even empty.
        && prev.classes[..] != ["mbin"]
        && prev.style.len() == next.style.len()
        && prev.style.iter().all(|property| next.style.contains(property))
}

/// Metrics of a symbol given by its name in the symbol table, or by its text.
fn find_metrics(text: &str, font: Font, mode: Mode) -> Option<CharMetrics> {
    let replace = data::find_symbol(mode, text).and_then(|symbol| symbol.replace);
    let c = replace.or_else(|| text.chars().next())?;
    data::char_metrics(c, font, mode)
}

/// A font and its class.
fn find_math_font(font: MathFont) -> (Font, &'static str) {
    match font {
        MathFont::Rm => (Font::MainRegular, "mathrm"),
        MathFont::It => (Font::MainItalic, "mathit"),
        MathFont::Bf => (Font::MainBold, "mathbf"),
        MathFont::Normal => (Font::MathItalic, "mathnormal"),
        MathFont::SfIt => (Font::SansSerifItalic, "mathsfit"),
        MathFont::Bb => (Font::AmsRegular, "mathbb"),
        MathFont::Cal => (Font::CaligraphicRegular, "mathcal"),
        MathFont::Frak => (Font::FrakturRegular, "mathfrak"),
        MathFont::Scr => (Font::ScriptRegular, "mathscr"),
        MathFont::Sf => (Font::SansSerifRegular, "mathsf"),
        MathFont::Tt => (Font::TypewriterRegular, "mathtt"),
        MathFont::BoldSymbol => (Font::MathBoldItalic, "boldsymbol"),
    }
}

/// Font of text in the current weight and shape.
/// KaTeX fails if there is no such font, but this returns the closest one.
fn text_font(family: TextFamily, options: &Options) -> Font {
    let is_bold = options.weight == Some(TextWeight::Bold);
    let is_italic = options.shape == Some(TextShape::Italic);
    match (family, is_bold, is_italic) {
        (TextFamily::Roman, false, false) => Font::MainRegular,
        (TextFamily::Roman, false, true) => Font::MainItalic,
        (TextFamily::Roman, true, false) => Font::MainBold,
        (TextFamily::Roman, true, true) => Font::MainBoldItalic,
        (TextFamily::SansSerif, false, false) => Font::SansSerifRegular,
        (TextFamily::SansSerif, false, true) => Font::SansSerifItalic,
        (TextFamily::SansSerif, true, _) => Font::SansSerifBold,
        (TextFamily::Typewriter, _, _) => Font::TypewriterRegular,
    }
}

fn family_class(family: TextFamily) -> &'static str {
    match family {
        TextFamily::Roman => "textrm",
        TextFamily::SansSerif => "textsf",
        TextFamily::Typewriter => "texttt",
    }
}

fn weight_class(weight: TextWeight) -> &'static str {
    match weight {
        TextWeight::Bold => "textbf",
        TextWeight::Medium => "textmd",
    }
}

fn shape_class(shape: TextShape) -> &'static str {
    match shape {
        TextShape::Italic => "textit",
        TextShape::Upright => "textup",
    }
}

#[derive(Clone, Copy, Debug)]
struct WideFont {
    math_class: &'static str,
    text_class: &'static str,
    font: Font,
}

const fn wide(math_class: &'static str, text_class: &'static str, font: Font) -> Option<WideFont> {
    Some(WideFont {
        math_class,
        text_class,
        font,
    })
}

const BOLD: Option<WideFont> = wide("mathbf", "textbf", Font::MainBold);
const SANS_SERIF: Option<WideFont> = wide("mathsf", "textsf", Font::SansSerifRegular);
const BOLD_SANS_SERIF: Option<WideFont> = wide("mathboldsf", "textboldsf", Font::SansSerifBold);
const MONOSPACE: Option<WideFont> = wide("mathtt", "texttt", Font::TypewriterRegular);

/// Font of a character among the mathematical alphanumeric symbols of Unicode.
fn wide_font(text: &str) -> Result<Option<WideFont>, ParseError> {
    let Some(c @ '\u{1d400}'..='\u{1d7ff}') = text.chars().next() else {
        return Ok(None);
    };
    let code = u32::from(c);
    Ok(match c {
        // Alphabets, each with capital then small letters.
        '\u{1d400}'..='\u{1d6a3}' => match (code - 0x1d400) / 26 {
            0 | 1 => BOLD,
            2 | 3 => wide("mathnormal", "textit", Font::MathItalic),
            4 | 5 => wide("boldsymbol", "boldsymbol", Font::MainBoldItalic),
            6 => wide("mathscr", "textscr", Font::ScriptRegular),
            10 | 11 => wide("mathfrak", "textfrak", Font::FrakturRegular),
            12 | 13 => wide("mathbb", "textbb", Font::AmsRegular),
            14 | 15 => wide("mathboldfrak", "textboldfrak", Font::FrakturRegular),
            16 | 17 => SANS_SERIF,
            18 | 19 => BOLD_SANS_SERIF,
            20 | 21 => wide("mathitsf", "textitsf", Font::SansSerifItalic),
            24 | 25 => MONOSPACE,
            _ => None,
        },
        '\u{1d6a5}' | '\u{1d6a6}' => BOLD,
        // Greek letters.
        '\u{1d6a7}'..='\u{1d7cd}' => None,
        '\u{1d7ce}'.. => match (code - 0x1d7ce) / 10 {
            0 => BOLD,
            1 => None,
            2 => SANS_SERIF,
            3 => BOLD_SANS_SERIF,
            _ => MONOSPACE,
        },
        _ => return Err(ParseError::new(format!("Unsupported character: {text}"))),
    })
}
