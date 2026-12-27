//! Tables generated from the KaTeX sources by `just data`, and lookups into them.

mod font_metrics;
mod functions;
pub mod index;
mod macros;
mod svg_paths;
mod symbols;
mod unicode;

pub use font_metrics::{Font, GlobalMetrics};
use index::NameIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Math,
    Text,
}

/// Metrics of a character, in ems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharMetrics {
    pub depth: f64,
    pub height: f64,
    pub italic: f64,
    pub skew: f64,
    pub width: f64,
}

const fn metrics(depth: f64, height: f64, italic: f64, skew: f64, width: f64) -> CharMetrics {
    CharMetrics {
        depth,
        height,
        italic,
        skew,
        width,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolFont {
    Main,
    Ams,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Bin,
    Close,
    Inner,
    Open,
    Punct,
    Rel,
    AccentToken,
    Mathord,
    OpToken,
    Spacing,
    Textord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub font: SymbolFont,
    pub group: Group,
    /// Character to display instead of the symbol's name.
    pub replace: Option<char>,
}

const fn symbol(font: SymbolFont, group: Group, replace: Option<char>) -> Symbol {
    Symbol {
        font,
        group,
        replace,
    }
}

/// How to parse an argument of a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgType {
    Color,
    Size,
    Url,
    Raw,
    Original,
    Hbox,
    Primitive,
    Math,
    Text,
}

/// How to parse a call to a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionSpec {
    pub num_args: usize,
    pub num_optional_args: usize,
    /// Optional arguments come first.
    pub arg_types: &'static [ArgType],
    pub allowed_in_argument: bool,
    pub allowed_in_text: bool,
    pub allowed_in_math: bool,
    pub infix: bool,
    /// Whether it is a TeX primitive.
    pub primitive: bool,
}

impl FunctionSpec {
    pub const DEFAULT: Self = FunctionSpec {
        num_args: 0,
        num_optional_args: 0,
        arg_types: &[],
        allowed_in_argument: false,
        allowed_in_text: false,
        allowed_in_math: true,
        infix: false,
        primitive: false,
    };
}

/// Commands that produce an accent, in each mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    pub text: &'static str,
    pub math: Option<&'static str>,
}

/// Plain version of a superscript or subscript character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupOrSub {
    pub plain: char,
    pub is_sub: bool,
}

fn find<T, K: Ord>(table: &'static [T], key: K, key_of: impl Fn(&T) -> K) -> Option<&'static T> {
    let i = table.binary_search_by_key(&key, key_of).ok()?;
    Some(&table[i])
}

pub fn find_symbol(mode: Mode, name: &str) -> Option<Symbol> {
    static MATH: NameIndex<4096> = NameIndex::new(symbols::MATH);
    static TEXT: NameIndex<2048> = NameIndex::new(symbols::TEXT);
    match mode {
        Mode::Math => MATH.find(symbols::MATH, name).copied(),
        Mode::Text => TEXT.find(symbols::TEXT, name).copied(),
    }
}

pub fn find_function(name: &str) -> Option<&'static FunctionSpec> {
    static INDEX: NameIndex<1024> = NameIndex::new(functions::FUNCTIONS);
    INDEX.find(functions::FUNCTIONS, name)
}

/// All functions, for tests.
#[cfg(test)]
pub fn functions() -> &'static [(&'static str, FunctionSpec)] {
    functions::FUNCTIONS
}

/// Body of a built-in macro, unless it is implemented in code.
pub fn find_macro(name: &str) -> Option<&'static str> {
    static INDEX: NameIndex<1024> = NameIndex::new(macros::MACROS);
    INDEX.find(macros::MACROS, name).copied()
}

pub fn svg_path(name: &str) -> Option<&'static str> {
    let i = svg_paths::PATHS
        .binary_search_by(|row| row.0.cmp(name))
        .ok()?;
    Some(svg_paths::PATHS[i].1)
}

/// Same as KaTeX's `getCharacterMetrics`.
pub fn char_metrics(c: char, font: Font, mode: Mode) -> Option<CharMetrics> {
    let table = font_metrics::CHAR_METRICS[font as usize];
    let get = |c| find(table, c, |row| row.0).map(|row| row.1);
    if let Some(metrics) = get(c) {
        return Some(metrics);
    }
    let c = match find(font_metrics::EXTRA_CHARS, c, |row| row.0) {
        Some(&(_, base)) => base,
        None => c,
    };
    get(c).or_else(|| {
        // Only the height matters for these scripts, and M is close enough.
        (mode == Mode::Text && script_of(c).is_some())
            .then(|| get('M'))
            .flatten()
    })
}

/// Font parameters for a size from 1 to 11.
pub fn global_metrics(size: usize) -> &'static GlobalMetrics {
    let index = match size {
        5.. => 0,
        3..=4 => 1,
        _ => 2,
    };
    &font_metrics::GLOBAL_METRICS[index]
}

/// Name of the script of a character, among those KaTeX allows in text mode.
pub fn script_of(c: char) -> Option<&'static str> {
    if c.is_ascii() {
        return None;
    }
    let code = u32::from(c);
    unicode::SCRIPT_BLOCKS
        .iter()
        .find(|&&(start, end, _)| (start..=end).contains(&code))
        .map(|row| row.2)
}

/// Commands for a combining accent.
pub fn find_accent(c: char) -> Option<Accent> {
    find(unicode::ACCENTS, c, |row| row.0).map(|&(_, text, math)| Accent { text, math })
}

/// Split an accented letter into a letter and combining accents.
pub fn decompose(c: char) -> Option<&'static str> {
    find(unicode::ACCENTED, c, |row| row.0).map(|row| row.1)
}

pub fn sup_or_sub(c: char) -> Option<SupOrSub> {
    find(unicode::SUPS_AND_SUBS, c, |row| row.0)
        .map(|&(_, plain, is_sub)| SupOrSub { plain, is_sub })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_sorted<T, K: Ord>(table: &'static [T], key: impl Fn(&'static T) -> K) {
        assert!(!table.is_empty());
        assert!(table.windows(2).all(|w| key(&w[0]) < key(&w[1])));
    }

    #[test]
    fn indexes_find_every_row() {
        for (name, symbol) in symbols::MATH {
            assert_eq!(find_symbol(Mode::Math, name), Some(*symbol));
        }
        for (name, symbol) in symbols::TEXT {
            assert_eq!(find_symbol(Mode::Text, name), Some(*symbol));
        }
        for (name, body) in macros::MACROS {
            assert_eq!(find_macro(name), Some(*body));
        }
        for (name, spec) in functions::FUNCTIONS {
            assert!(std::ptr::eq(find_function(name).unwrap(), spec));
        }
        for name in ["", "\\", "\\nothing"] {
            assert_eq!(find_macro(name), None);
            assert!(find_function(name).is_none());
        }
    }

    #[test]
    fn tables_are_sorted() {
        for table in font_metrics::CHAR_METRICS {
            assert_sorted(table, |row| row.0);
        }
        assert_sorted(font_metrics::EXTRA_CHARS, |row| row.0);
        assert_sorted(symbols::MATH, |row| row.0);
        assert_sorted(symbols::TEXT, |row| row.0);
        assert_sorted(macros::MACROS, |row| row.0);
        assert_sorted(functions::FUNCTIONS, |row| row.0);
        assert_sorted(svg_paths::PATHS, |row| row.0);
        assert_sorted(unicode::ACCENTS, |row| row.0);
        assert_sorted(unicode::ACCENTED, |row| row.0);
        assert_sorted(unicode::SUPS_AND_SUBS, |row| row.0);
    }

    #[test]
    fn metrics_fallbacks() {
        let get = |c, mode| char_metrics(c, Font::MainRegular, mode);
        let m = get('M', Mode::Math);
        assert!(m.is_some());
        // Cyrillic Em borrows the metrics of M in both modes.
        assert_eq!(get('\u{41c}', Mode::Math), m);
        // CJK does so in text mode only.
        assert_eq!(get('\u{4e00}', Mode::Text), m);
        assert_eq!(get('\u{4e00}', Mode::Math), None);
    }

    #[test]
    fn lookups() {
        let alpha = find_symbol(Mode::Math, "\\alpha").unwrap();
        assert_eq!(
            alpha,
            symbol(SymbolFont::Main, Group::Mathord, Some('\u{3b1}'))
        );
        assert_eq!(find_symbol(Mode::Text, "\\alpha"), None);
        assert_eq!(find_macro("\\ne"), Some("\\neq"));
        assert_eq!(decompose('\u{e9}'), Some("e\u{301}"));
        assert_eq!(find_accent('\u{30b}').unwrap().math, None);
        assert!(sup_or_sub('\u{2080}').unwrap().is_sub);
        assert!(!sup_or_sub('\u{b2}').unwrap().is_sub);
        assert_eq!(global_metrics(5).quad, 1.0);
        assert_eq!(global_metrics(4).quad, 1.171);
        assert_eq!(global_metrics(1).quad, 1.472);
    }
}
