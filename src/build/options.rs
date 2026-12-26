//! The current style, size, color and font. Port of KaTeX's `Options.ts` and `Style.ts`.

use crate::{
    data::{self, GlobalMetrics},
    parse_node::{self, MathFont},
};

/// A TeX style, such as cramped scriptstyle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MathStyle {
    /// 0 for display, 1 for text, 2 for script and 3 for scriptscript.
    pub level: u8,
    pub cramped: bool,
}

impl MathStyle {
    pub const DISPLAY: Self = MathStyle {
        level: 0,
        cramped: false,
    };
    pub const TEXT: Self = MathStyle {
        level: 1,
        cramped: false,
    };
    pub const SCRIPT: Self = MathStyle {
        level: 2,
        cramped: false,
    };
    pub const SCRIPT_SCRIPT: Self = MathStyle {
        level: 3,
        cramped: false,
    };

    pub fn is_display(self) -> bool {
        self.level == 0
    }

    pub fn sup(self) -> Self {
        let level = if self.level < 2 { 2 } else { 3 };
        MathStyle { level, ..self }
    }

    pub fn sub(self) -> Self {
        self.sup().cramp()
    }

    pub fn frac_num(self) -> Self {
        let level = (self.level + 1).min(3);
        MathStyle { level, ..self }
    }

    pub fn frac_den(self) -> Self {
        self.frac_num().cramp()
    }

    pub fn cramp(self) -> Self {
        MathStyle {
            cramped: true,
            ..self
        }
    }

    /// The text or display version of the style.
    pub fn text(self) -> Self {
        let level = self.level.min(1);
        MathStyle { level, ..self }
    }

    pub fn is_tight(self) -> bool {
        self.level >= 2
    }
}

impl From<parse_node::Style> for MathStyle {
    fn from(style: parse_node::Style) -> Self {
        MathStyle {
            level: style as u8,
            cramped: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFamily {
    Roman,
    SansSerif,
    Typewriter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWeight {
    Bold,
    Medium,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextShape {
    Italic,
    Upright,
}

/// Size of `\normalsize`.
pub const BASE_SIZE: u8 = 6;

/// For each size, the ones of its script and scriptscript styles.
const SCRIPT_SIZES: [[u8; 2]; 11] = [
    [1, 1],
    [1, 1],
    [1, 1],
    [2, 1],
    [2, 1],
    [3, 1],
    [4, 2],
    [6, 3],
    [7, 6],
    [8, 7],
    [10, 9],
];

const MULTIPLIERS: [f64; 11] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.2, 1.44, 1.728, 2.074, 2.488];

const SIZE_CLASSES: [&str; 11] = [
    "size1", "size2", "size3", "size4", "size5", "size6", "size7", "size8", "size9", "size10",
    "size11",
];

const RESET_SIZE_CLASSES: [&str; 11] = [
    "reset-size1",
    "reset-size2",
    "reset-size3",
    "reset-size4",
    "reset-size5",
    "reset-size6",
    "reset-size7",
    "reset-size8",
    "reset-size9",
    "reset-size10",
    "reset-size11",
];

pub fn reset_size_class(size: u8) -> &'static str {
    RESET_SIZE_CLASSES[usize::from(size) - 1]
}

#[derive(Clone, Copy, Debug)]
pub struct Options<'a> {
    pub style: MathStyle,
    pub color: Option<&'a str>,
    pub phantom: bool,
    /// From 1 to 11, in the current style.
    pub size: u8,
    /// The size in textstyle.
    pub text_size: u8,
    /// Font of math, or of text after an old command such as `\rm`.
    pub font: Option<MathFont>,
    pub family: Option<TextFamily>,
    pub weight: Option<TextWeight>,
    pub shape: Option<TextShape>,
}

fn size_at_style(size: u8, style: MathStyle) -> u8 {
    match style.level {
        0 | 1 => size,
        level => SCRIPT_SIZES[usize::from(size) - 1][usize::from(level) - 2],
    }
}

impl<'a> Options<'a> {
    pub fn new(style: MathStyle) -> Self {
        Options {
            style,
            color: None,
            phantom: false,
            size: BASE_SIZE,
            text_size: BASE_SIZE,
            font: None,
            family: None,
            weight: None,
            shape: None,
        }
    }

    pub fn having_style(self, style: MathStyle) -> Self {
        if style == self.style {
            return self;
        }
        Options {
            style,
            size: size_at_style(self.text_size, style),
            ..self
        }
    }

    pub fn having_size(self, size: u8) -> Self {
        if self.size == size && self.text_size == size {
            return self;
        }
        Options {
            style: self.style.text(),
            size,
            text_size: size,
            ..self
        }
    }

    /// Change the style and go back to `\normalsize`.
    pub fn having_base_style(self, style: MathStyle) -> Self {
        Options {
            style,
            size: size_at_style(BASE_SIZE, style),
            ..self
        }
    }

    /// Go back to `\normalsize`, at the scale of the current style.
    pub fn having_base_sizing(self) -> Self {
        Options {
            style: self.style.text(),
            size: size_at_style(BASE_SIZE, self.style),
            ..self
        }
    }

    pub fn with_phantom(self) -> Self {
        Options {
            phantom: true,
            ..self
        }
    }

    pub fn with_color(self, color: &'a str) -> Self {
        Options {
            color: Some(color),
            ..self
        }
    }

    pub fn with_font(self, font: Option<MathFont>) -> Self {
        Options { font, ..self }
    }

    pub fn multiplier(&self) -> f64 {
        MULTIPLIERS[usize::from(self.size) - 1]
    }

    pub fn metrics(&self) -> &'static GlobalMetrics {
        data::global_metrics(self.size.into())
    }

    /// Color to give to nodes, if not the default one.
    pub fn css_color(&self) -> Option<&'a str> {
        if self.phantom {
            Some("transparent")
        } else {
            self.color
        }
    }

    /// Classes that change the size from the one of `old`, or none if it is the same.
    pub fn sizing_classes(&self, old: &Options) -> &'static [&'static str] {
        // All the combinations, so that nothing is allocated.
        const CLASSES: [[[&str; 3]; 11]; 11] = {
            let mut classes = [[[""; 3]; 11]; 11];
            let mut i = 0;
            while i < 121 {
                let (old, new) = (i / 11, i % 11);
                classes[old][new] = ["katex-sizing", RESET_SIZE_CLASSES[old], SIZE_CLASSES[new]];
                i += 1;
            }
            classes
        };
        static TABLE: [[[&str; 3]; 11]; 11] = CLASSES;
        if old.size == self.size {
            return &[];
        }
        &TABLE[usize::from(old.size) - 1][usize::from(self.size) - 1]
    }
}

impl Options<'_> {
    /// Classes that change the size to the one of `\normalsize`.
    pub fn base_sizing_classes(&self) -> &'static [&'static str] {
        Options {
            size: BASE_SIZE,
            ..*self
        }
        .sizing_classes(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles() {
        // Level then cramped, like the tables of Style.ts.
        let id = |style: MathStyle| style.level * 2 + u8::from(style.cramped);
        let table = |change: fn(MathStyle) -> MathStyle| -> Vec<u8> {
            (0..8)
                .map(|i| MathStyle {
                    level: i / 2,
                    cramped: i % 2 == 1,
                })
                .map(|style| id(change(style)))
                .collect()
        };
        assert_eq!(table(MathStyle::sup), [4, 5, 4, 5, 6, 7, 6, 7]);
        assert_eq!(table(MathStyle::sub), [5, 5, 5, 5, 7, 7, 7, 7]);
        assert_eq!(table(MathStyle::frac_num), [2, 3, 4, 5, 6, 7, 6, 7]);
        assert_eq!(table(MathStyle::frac_den), [3, 3, 5, 5, 7, 7, 7, 7]);
        assert_eq!(table(MathStyle::text), [0, 1, 2, 3, 2, 3, 2, 3]);
    }

    #[test]
    fn sizes() {
        let normal = Options::new(MathStyle::TEXT);
        let script = normal.having_style(MathStyle::TEXT.sup());
        assert_eq!(script.size, 3);
        assert_eq!(script.having_style(MathStyle::DISPLAY).size, 6);
        assert_eq!(
            script.sizing_classes(&normal),
            ["katex-sizing", "reset-size6", "size3"]
        );
        assert!(normal.sizing_classes(&normal).is_empty());
        assert_eq!(script.having_size(8).style, MathStyle::TEXT);
    }
}
