//! Arguments of functions.

use bumpalo::collections::{String as BumpString, Vec as BumpVec};

use super::{GroupName, Parser};
use crate::{
    data::{ArgType, FunctionSpec, Mode},
    error::ParseError,
    lexer::Catcode,
    parse_node::{OrdGroup, ParseNode, Style},
    token::{SourceLocation, Token},
    units::{Measurement, Unit},
};

/// Mandatory and optional arguments.
pub struct Args<'a> {
    pub args: BumpVec<'a, ParseNode<'a>>,
    pub opt_args: BumpVec<'a, Option<ParseNode<'a>>>,
}

impl<'a> Parser<'a> {
    /// Parse the arguments of a function, or of an environment if `func` is `\begin{name}`.
    pub(super) fn parse_arguments(
        &mut self,
        func: &'a str,
        spec: &FunctionSpec,
    ) -> Result<Args<'a>, ParseError> {
        let mut args = BumpVec::new_in(self.arena);
        let mut opt_args = BumpVec::new_in(self.arena);
        for i in 0..spec.num_optional_args + spec.num_args {
            let is_optional = i < spec.num_optional_args;
            let mut arg_type = spec.arg_types.get(i).copied();
            if (spec.primitive && arg_type.is_none())
                // \sqrt is a primitive when it has no optional argument.
                || (func == "\\sqrt" && i == 1 && matches!(opt_args[..], [None]))
            {
                arg_type = Some(ArgType::Primitive);
            }
            let arg = self.parse_argument(GroupName::Argument(func), arg_type, is_optional)?;
            if is_optional {
                opt_args.push(arg);
            } else {
                args.push(arg.expect("mandatory arguments are never missing"));
            }
        }
        Ok(Args { args, opt_args })
    }

    /// Returns `None` only if an optional argument is missing.
    fn parse_argument(
        &mut self,
        name: GroupName<'a>,
        arg_type: Option<ArgType>,
        is_optional: bool,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        match arg_type {
            Some(ArgType::Color) => self.parse_color(is_optional),
            Some(ArgType::Size) => self.parse_size(is_optional),
            Some(ArgType::Url) => self.parse_url(is_optional),
            Some(ArgType::Raw) => self.parse_raw(is_optional),
            Some(ArgType::Math) => self.parse_argument_group(is_optional, Some(Mode::Math)),
            Some(ArgType::Text) => self.parse_argument_group(is_optional, Some(Mode::Text)),
            Some(ArgType::Hbox) => {
                // Like \text, but in \textstyle and without the math font.
                let group = self.parse_argument_group(is_optional, Some(Mode::Text))?;
                Ok(group.map(|group| ParseNode::Styling {
                    body: self.arena.alloc_slice_copy(&[group]),
                    style: Style::Text,
                    reset_font: true,
                }))
            }
            Some(ArgType::Primitive) => {
                debug_assert!(!is_optional);
                match self.parse_group(name, None)? {
                    Some(group) => Ok(Some(group)),
                    None => {
                        let loc = self.fetch()?.loc;
                        Err(ParseError::at(format!("Expected group as {name}"), loc))
                    }
                }
            }
            Some(ArgType::Original) | None => self.parse_argument_group(is_optional, None),
        }
    }

    /// Parse an argument in the given mode, or in the current one.
    pub(super) fn parse_argument_group(
        &mut self,
        is_optional: bool,
        mode: Option<Mode>,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        let Some(token) = self.gullet.scan_argument(is_optional)? else {
            return Ok(None);
        };
        let outer_mode = self.gullet.mode;
        self.gullet.mode = mode.unwrap_or(outer_mode);
        self.gullet.macros.begin_group();
        let body = self.parse_expression(false, Some(Token::EOF))?;
        self.expect(Token::EOF)?;
        self.gullet.macros.end_group();
        self.gullet.mode = outer_mode;
        Ok(Some(ParseNode::OrdGroup(OrdGroup {
            body,
            loc: self.alloc_loc(token.loc),
            semisimple: false,
        })))
    }

    /// Parse an argument as a string, returned as the text of a token.
    pub(super) fn parse_string(
        &mut self,
        is_optional: bool,
    ) -> Result<Option<Token<'a>>, ParseError> {
        let Some(mut arg) = self.gullet.scan_argument(is_optional)? else {
            return Ok(None);
        };
        let mut text = BumpString::new_in(self.arena);
        loop {
            let token = self.fetch()?;
            self.consume();
            if token.is_eof() {
                break;
            }
            text.push_str(token.text);
        }
        arg.text = text.into_bump_str();
        Ok(Some(arg))
    }

    fn parse_raw(&mut self, is_optional: bool) -> Result<Option<ParseNode<'a>>, ParseError> {
        // Up to the opening brace, % still starts a comment.
        self.gullet.consume_spaces()?;
        let percent = self.gullet.lexer.percent;
        self.gullet.lexer.percent = Catcode::Other;
        let arg = self.parse_string(is_optional)?;
        self.gullet.lexer.percent = percent;
        Ok(arg.map(|arg| ParseNode::Raw(arg.text)))
    }

    fn parse_url(&mut self, is_optional: bool) -> Result<Option<ParseNode<'a>>, ParseError> {
        let lexer = &mut self.gullet.lexer;
        let (percent, tilde) = (lexer.percent, lexer.tilde);
        lexer.percent = Catcode::Active;
        lexer.tilde = Catcode::Other;
        let arg = self.parse_string(is_optional)?;
        let lexer = &mut self.gullet.lexer;
        (lexer.percent, lexer.tilde) = (percent, tilde);
        Ok(arg.map(|arg| ParseNode::Url(self.unescape_url(arg.text))))
    }

    /// Remove the backslash of escaped characters, and keep the other ones.
    fn unescape_url(&self, url: &'a str) -> &'a str {
        if !url.contains('\\') {
            return url;
        }
        let mut output = BumpString::with_capacity_in(url.len(), self.arena);
        let mut chars = url.chars().peekable();
        while let Some(c) = chars.next() {
            let escaped = chars.next_if(|next| c == '\\' && "#$%&~_^{}".contains(*next));
            output.push(escaped.unwrap_or(c));
        }
        output.into_bump_str()
    }

    pub(super) fn parse_color(
        &mut self,
        is_optional: bool,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        let Some(arg) = self.parse_string(is_optional)? else {
            return Ok(None);
        };
        let is_hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
        let color = match arg.text.strip_prefix('#') {
            Some(hex) if matches!(hex.len(), 3 | 4 | 6 | 8) && is_hex(hex) => arg.text,
            None if arg.text.len() == 6 && is_hex(arg.text) => {
                bumpalo::format!(in self.arena, "#{}", arg.text).into_bump_str()
            }
            None if !arg.text.is_empty() && arg.text.bytes().all(|b| b.is_ascii_alphabetic()) => {
                arg.text
            }
            _ => {
                return Err(ParseError::at(
                    format!("Invalid color: '{}'", arg.text),
                    arg.loc,
                ));
            }
        };
        Ok(Some(ParseNode::ColorToken(color)))
    }

    pub(super) fn parse_size(
        &mut self,
        is_optional: bool,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        // Without expanding the argument.
        self.gullet.consume_spaces()?;
        let arg = if !is_optional && self.gullet.future()?.text != "{" {
            Some(self.parse_unbraced_size()?)
        } else {
            self.parse_string(is_optional)?
        };
        let Some(arg) = arg else {
            return Ok(None);
        };
        // For \above{} and \genfrac.
        let is_blank = !is_optional && arg.text.is_empty();
        let text = if is_blank { "0pt" } else { arg.text };
        let Some((number, unit)) = find_size(text) else {
            return Err(ParseError::at(format!("Invalid size: '{text}'"), arg.loc));
        };
        let Some(unit) = Unit::from_name(unit) else {
            return Err(ParseError::at(format!("Invalid unit: '{unit}'"), arg.loc));
        };
        let value = Measurement { number, unit };
        Ok(Some(ParseNode::Size { value, is_blank }))
    }

    /// Consume tokens as long as they look like a size.
    fn parse_unbraced_size(&mut self) -> Result<Token<'a>, ParseError> {
        let first = self.fetch()?;
        let mut last = first;
        let mut text = BumpString::new_in(self.arena);
        loop {
            let token = self.fetch()?;
            let len = text.len();
            text.push_str(token.text);
            if token.is_eof() || !is_size_prefix(&text) {
                text.truncate(len);
                break;
            }
            last = token;
            self.consume();
        }
        if text.is_empty() {
            return Err(ParseError::at(
                format!("Invalid size: '{}'", first.text),
                first.loc,
            ));
        }
        Ok(Token::new(
            text.into_bump_str(),
            SourceLocation::range(first.loc, last.loc),
        ))
    }
}

fn skip_spaces(s: &str) -> &str {
    s.trim_start_matches(' ')
}

fn skip_digits(s: &str) -> &str {
    s.trim_start_matches(|c: char| c.is_ascii_digit())
}

/// Whether `s` matches `/^[-+]? *(?:$|\d+|\d+\.\d*|\.\d*) *[a-z]{0,2} *$/`.
fn is_size_prefix(s: &str) -> bool {
    let start = skip_spaces(s.strip_prefix(['-', '+']).unwrap_or(s));
    let rest = skip_digits(start);
    let rest = rest.strip_prefix('.').map_or(rest, skip_digits);
    if rest.len() == start.len() {
        return start.is_empty();
    }
    let unit = skip_spaces(rest).trim_end_matches(' ');
    unit.len() <= 2 && unit.bytes().all(|b| b.is_ascii_lowercase())
}

/// First match of `/([-+]?) *(\d+(?:\.\d*)?|\.\d+) *([a-z]{2})/`, as a number and its unit.
pub(super) fn find_size(s: &str) -> Option<(f64, &str)> {
    let mut rest = s;
    while let Some(first) = rest.chars().next() {
        let start = skip_spaces(rest.strip_prefix(['-', '+']).unwrap_or(rest));
        let mut end = skip_digits(start);
        if let Some(decimals) = end.strip_prefix('.') {
            let after = skip_digits(decimals);
            // A dot needs a digit on either side.
            if end.len() < start.len() || after.len() < decimals.len() {
                end = after;
            }
        }
        let number = &start[..start.len() - end.len()];
        let end = skip_spaces(end);
        if !number.is_empty()
            && let Some(unit) = end.get(..2)
            && unit.bytes().all(|b| b.is_ascii_lowercase())
        {
            let number: f64 = number.parse().ok()?;
            return Some((if first == '-' { -number } else { number }, unit));
        }
        // No match can start before the point of failure, except in the part already skipped,
        // where it would fail there too.
        rest = if end.len() < rest.len() {
            end
        } else {
            &rest[first.len_utf8()..]
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_prefixes() {
        for s in [
            "", "-", "+ ", "1", "- 1.", ".", ".5", "1.5 e", "1em", "1 em  ",
        ] {
            assert!(is_size_prefix(s), "{s:?}");
        }
        for s in ["e", "1emx", "1e m", "1.5.", "--", "1E", "[", "- em"] {
            assert!(!is_size_prefix(s), "{s:?}");
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(find_size("1em"), Some((1.0, "em")));
        assert_eq!(find_size("- 1.5  ex "), Some((-1.5, "ex")));
        assert_eq!(find_size("+.5mu"), Some((0.5, "mu")));
        assert_eq!(find_size("x2.pt"), Some((2.0, "pt")));
        assert_eq!(find_size("1 -2emx"), Some((-2.0, "em")));
        assert_eq!(find_size("1e2em"), Some((2.0, "em")));
        assert_eq!(find_size("1..5em"), Some((0.5, "em")));
        assert_eq!(find_size("--3zz"), Some((-3.0, "zz")));
        for s in ["", ".em", "1", "1e", "1 \u{e9}m", "em", "-"] {
            assert_eq!(find_size(s), None, "{s:?}");
        }
    }
}
