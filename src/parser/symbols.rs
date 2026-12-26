//! Single symbols, and the accents and ligatures made from characters.

use bumpalo::collections::Vec as BumpVec;

use super::Parser;
use crate::{
    data::{self, Group, Mode},
    error::ParseError,
    parse_node::{Accent, ParseNode, Symbol},
    token::{SourceLocation, Token},
};

/// Letters that KaTeX renders in math mode, unlike LaTeX.
const EXTRA_LATIN: [&str; 3] = ["\u{d0}", "\u{de}", "\u{fe}"];

impl<'a> Parser<'a> {
    /// Parse a symbol, possibly with combining accents, or a `\verb`.
    /// Returns `None` and consumes nothing if the next token is something else.
    pub(super) fn parse_symbol(&mut self) -> Result<Option<ParseNode<'a>>, ParseError> {
        let token = self.fetch()?;
        if let Some(verb) = parse_verb(token.text) {
            self.consume();
            return Ok(Some(verb));
        }

        let mode = self.gullet.mode;
        let mut base = token.text.trim_end_matches(is_combining);
        let mut accents = ["", &token.text[base.len()..]];
        // Split a precomposed letter, unless it is a symbol by itself.
        let mut chars = base.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && let Some(decomposed) = data::decompose(c)
            && data::find_symbol(mode, base).is_none()
        {
            if mode == Mode::Math {
                self.report_text_in_math(
                    &format!("Accented Unicode text character \"{c}\""),
                    token,
                )?;
            }
            base = decomposed.trim_end_matches(is_combining);
            accents[0] = &decomposed[base.len()..];
        }
        if accents != ["", ""] {
            base = match base {
                "i" => "\u{131}",
                "j" => "\u{237}",
                _ => base,
            };
        }

        let Some(symbol) = self.find_symbol(base, token)? else {
            return Ok(None);
        };
        self.consume();
        let mut node = ParseNode::Symbol(symbol);
        for c in accents.into_iter().flat_map(str::chars) {
            let Some(accent) = data::find_accent(c) else {
                return Err(ParseError::at(format!("Unknown accent ' {c}'"), token.loc));
            };
            let label = match mode {
                Mode::Math => accent.math.unwrap_or(accent.text),
                Mode::Text => accent.text,
            };
            node = ParseNode::Accent(self.arena.alloc(Accent {
                label,
                base: node,
                loc: symbol.loc,
                is_stretchy: false,
                is_shifty: true,
                mode,
            }));
        }
        Ok(Some(node))
    }

    fn find_symbol(
        &self,
        text: &'a str,
        token: Token<'a>,
    ) -> Result<Option<Symbol<'a>>, ParseError> {
        let mode = self.gullet.mode;
        if let Some(symbol) = data::find_symbol(mode, text) {
            if mode == Mode::Math && EXTRA_LATIN.contains(&text) {
                self.report_text_in_math(
                    &format!("Latin-1/Unicode text character \"{text}\""),
                    token,
                )?;
            }
            return Ok(Some(Symbol {
                text,
                loc: self.alloc_loc(token.loc),
                group: symbol.group,
                mode,
            }));
        }
        // Not a symbol: EOF, ^, _, {, }, etc.
        let Some(c) = text.chars().next().filter(|c| !c.is_ascii()) else {
            return Ok(None);
        };
        // KaTeX only looks at the first UTF-16 code unit.
        let is_bmp = c <= '\u{ffff}';
        if !is_bmp || data::script_of(c).is_none() {
            let shown = if is_bmp {
                c
            } else {
                char::REPLACEMENT_CHARACTER
            };
            let unit = c.encode_utf16(&mut [0; 2])[0];
            self.options.strict.report(
                "unknownSymbol",
                &format!("Unrecognized Unicode character \"{shown}\" ({unit})"),
                token.loc,
            )?;
        } else if mode == Mode::Math {
            self.report_text_in_math(&format!("Unicode text character \"{c}\""), token)?;
        }
        // LaTeX would need \text to render it.
        Ok(Some(Symbol {
            text,
            loc: self.alloc_loc(token.loc),
            group: Group::Textord,
            mode: Mode::Text,
        }))
    }

    fn report_text_in_math(&self, what: &str, token: Token<'a>) -> Result<(), ParseError> {
        self.options.strict.report(
            "unicodeTextInMathMode",
            &format!("{what} used in math mode"),
            token.loc,
        )
    }

    /// Replace runs such as `--` or `''` by a single symbol.
    pub(super) fn form_ligatures(&self, nodes: &mut BumpVec<'a, ParseNode<'a>>) {
        let mut read = 0;
        let mut write = 0;
        while read < nodes.len() {
            let (node, len) = match find_ligature(&nodes[read..]) {
                Some((text, first, last)) => {
                    let loc = SourceLocation::range(first.loc.copied(), last.loc.copied());
                    let symbol = Symbol {
                        text,
                        loc: self.alloc_loc(loc),
                        group: Group::Textord,
                        mode: Mode::Text,
                    };
                    (ParseNode::Symbol(symbol), text.len())
                }
                None => (nodes[read], 1),
            };
            nodes[write] = node;
            read += len;
            write += 1;
        }
        nodes.truncate(write);
    }
}

/// Ligature at the start of `nodes`, with its first and last symbols.
fn find_ligature<'a>(nodes: &[ParseNode<'a>]) -> Option<(&'static str, Symbol<'a>, Symbol<'a>)> {
    let textord = |i: usize| match nodes.get(i) {
        Some(ParseNode::Symbol(symbol)) if symbol.group == Group::Textord => Some(*symbol),
        _ => None,
    };
    let (first, second) = (textord(0)?, textord(1)?);
    if first.text != second.text {
        return None;
    }
    match first.text {
        "-" => Some(match textord(2).filter(|third| third.text == "-") {
            Some(third) => ("---", first, third),
            None => ("--", first, second),
        }),
        "'" => Some(("''", first, second)),
        "`" => Some(("``", first, second)),
        _ => None,
    }
}

/// Parse a complete `\verb` token, whose delimiters the lexer has checked.
fn parse_verb(text: &str) -> Option<ParseNode<'_>> {
    let arg = text.strip_prefix("\\verb")?;
    if arg.is_empty() || arg.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let (arg, star) = match arg.strip_prefix('*') {
        Some(arg) => (arg, true),
        None => (arg, false),
    };
    let delim = arg.chars().next()?;
    let body = arg.strip_prefix(delim)?.strip_suffix(delim)?;
    Some(ParseNode::Verb { body, star })
}

fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}
