//! Built-in macros that need code, from KaTeX's `macros.ts`.

use super::{Expansion, Macro, MacroExpander, TokenMacro};
use crate::{
    data::{self, Group, Mode},
    error::ParseError,
    token::Token,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Noexpand,
    Expandafter,
    FirstOfTwo,
    SecondOfTwo,
    IfNextChar,
    TextOrMath,
    Char,
    Newcommand,
    Renewcommand,
    Providecommand,
    Message,
    Show,
    Dots,
    Dotso,
    Dotsc,
    Cdots,
    TagLiteral,
    Braket,
    BraketSet,
}

#[derive(Debug)]
pub struct BraketBar<'a> {
    /// Whether this is `\|`, or `|`.
    double: bool,
    /// Only the first bar is special.
    once: bool,
    /// Replacements of `|` and `\|`, in reverse order.
    middle: &'a [Token<'a>],
    middle_double: &'a [Token<'a>],
    /// Definitions of `|` and `\|` outside.
    old_middle: Option<Macro<'a>>,
    old_middle_double: Option<Macro<'a>>,
}

/// Any built-in macro.
pub fn find(name: &str) -> Option<Macro<'static>> {
    if let Some(body) = data::find_macro(name) {
        return Some(Macro::Text(body));
    }
    Some(Macro::Builtin(match name {
        "\\noexpand" => Builtin::Noexpand,
        "\\expandafter" => Builtin::Expandafter,
        "\\@firstoftwo" => Builtin::FirstOfTwo,
        "\\@secondoftwo" => Builtin::SecondOfTwo,
        "\\@ifnextchar" => Builtin::IfNextChar,
        "\\TextOrMath" => Builtin::TextOrMath,
        "\\char" => Builtin::Char,
        "\\newcommand" => Builtin::Newcommand,
        "\\renewcommand" => Builtin::Renewcommand,
        "\\providecommand" => Builtin::Providecommand,
        "\\message" | "\\errmessage" => Builtin::Message,
        "\\show" => Builtin::Show,
        "\\dots" => Builtin::Dots,
        "\\dotso" => Builtin::Dotso,
        "\\dotsc" => Builtin::Dotsc,
        "\\cdots" => Builtin::Cdots,
        "\\tag@literal" => Builtin::TagLiteral,
        "\\bra@ket" => Builtin::Braket,
        "\\bra@set" => Builtin::BraketSet,
        _ => return None,
    }))
}

impl<'a> MacroExpander<'a> {
    pub(super) fn run_builtin(&mut self, builtin: Builtin) -> Result<Expansion<'a>, ParseError> {
        let body = match builtin {
            Builtin::Noexpand => {
                let mut token = self.pop_token()?;
                if self.is_expandable(token.text) {
                    token.noexpand = true;
                    token.treat_as_relax = true;
                }
                return Ok(vec![token].into());
            }
            Builtin::Expandafter => {
                let token = self.pop_token()?;
                self.expand_once(true)?;
                return Ok(vec![token].into());
            }
            Builtin::FirstOfTwo => return self.choose(true),
            Builtin::SecondOfTwo => return self.choose(false),
            Builtin::TextOrMath => return self.choose(self.mode == Mode::Text),
            Builtin::IfNextChar => {
                let symbol = self.consume_arg(&[])?.tokens;
                let then = self.consume_arg(&[])?.tokens;
                let otherwise = self.consume_arg(&[])?.tokens;
                self.consume_spaces()?;
                let next = self.future()?.text;
                let is_match = matches!(&symbol[..], [token] if token.text == next);
                return Ok(if is_match { then } else { otherwise }.into());
            }
            Builtin::Braket => return self.expand_braket(false),
            Builtin::BraketSet => return self.expand_braket(true),
            Builtin::Char => {
                let code = self.parse_char_code()?;
                self.arena.alloc_str(&format!("\\@char{{{code}}}"))
            }
            Builtin::Newcommand => self.newcommand(false, true, false)?,
            Builtin::Renewcommand => self.newcommand(true, false, false)?,
            Builtin::Providecommand => self.newcommand(true, true, true)?,
            Builtin::Message => {
                self.consume_arg(&[])?;
                ""
            }
            Builtin::Show => {
                self.pop_token()?;
                ""
            }
            Builtin::Dots => dots(self.expand_after_future()?.text),
            Builtin::Dotso => match self.future()?.text {
                next if has_space_after_dots(next) => "\\ldots\\,",
                _ => "\\ldots",
            },
            Builtin::Dotsc => match self.future()?.text {
                next if has_space_after_dots(next) && next != "," => "\\ldots\\,",
                _ => "\\ldots",
            },
            Builtin::Cdots => match self.future()?.text {
                next if has_space_after_dots(next) => "\\@cdots\\,",
                _ => "\\@cdots",
            },
            Builtin::TagLiteral => {
                if self.macros.has("\\df@tag") {
                    return Err(ParseError::new("Multiple \\tag"));
                }
                "\\gdef\\df@tag{\\text{#1}}"
            }
        };
        self.tokenize(body)
    }

    /// Consume two arguments and keep one.
    fn choose(&mut self, first: bool) -> Result<Expansion<'a>, ParseError> {
        let a = self.consume_arg(&[])?.tokens;
        let b = self.consume_arg(&[])?.tokens;
        Ok(if first { a } else { b }.into())
    }

    /// Parse the number after `\char`: `123`, `'123` in octal, `"123` in hexadecimal,
    /// or a character code as `` `x `` or `` `\x ``.
    fn parse_char_code(&mut self) -> Result<f64, ParseError> {
        let mut token = self.pop_token()?;
        let base = match token.text {
            "'" => 8,
            "\"" => 16,
            "`" => {
                let text = self.pop_token()?.text;
                if text == Token::EOF {
                    return Err(ParseError::new("\\char` missing argument"));
                }
                let c = text.strip_prefix('\\').unwrap_or(text);
                // KaTeX only sees the first half of a surrogate pair.
                return Ok(c.encode_utf16().next().map_or(f64::NAN, f64::from));
            }
            _ => 10,
        };
        if base != 10 {
            token = self.pop_token()?;
        }
        let Some(mut number) = digit(token.text, base) else {
            return Err(ParseError::new(format!(
                "Invalid base-{base} digit {}",
                token.text
            )));
        };
        while let Some(digit) = digit(self.future()?.text, base) {
            number = number * f64::from(base) + digit;
            self.pop_token()?;
        }
        Ok(number)
    }

    /// `\newcommand` and its variants.
    /// They expand to nothing.
    fn newcommand(
        &mut self,
        exists_ok: bool,
        nonexists_ok: bool,
        skip_if_exists: bool,
    ) -> Result<&'static str, ParseError> {
        let [name] = self.consume_arg(&[])?.tokens[..] else {
            return Err(ParseError::new(
                "\\newcommand's first argument must be a macro name",
            ));
        };
        let name = name.text;
        let exists = self.is_defined(name);
        if exists && !exists_ok {
            return Err(ParseError::new(format!(
                "\\newcommand{{{name}}} attempting to redefine {name}; use \\renewcommand"
            )));
        }
        if !exists && !nonexists_ok {
            return Err(ParseError::new(format!(
                "\\renewcommand{{{name}}} when command {name} does not yet exist; use \\newcommand"
            )));
        }

        let mut num_args = 0;
        let mut body = self.consume_arg(&[])?.tokens;
        if matches!(body[..], [token] if token.text == "[") {
            let mut text = String::new();
            loop {
                let token = self.expand_next_token()?;
                if token.text == "]" || token.is_eof() {
                    break;
                }
                text.push_str(token.text);
            }
            let digits = text.trim_matches(is_js_space);
            if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
                return Err(ParseError::new(format!(
                    "Invalid number of arguments: {text}"
                )));
            }
            num_args = digits.parse().unwrap_or(usize::MAX);
            body = self.consume_arg(&[])?.tokens;
        }

        if !(exists && skip_if_exists) {
            let definition = self.arena.alloc(TokenMacro {
                tokens: self.arena.alloc_slice_copy(&body),
                num_args,
                ..TokenMacro::default()
            });
            self.macros.set(name, Some(Macro::Tokens(definition)));
        }
        Ok("")
    }

    /// `\bra@ket` and `\bra@set`, with arguments left, middle, double middle, right and content.
    fn expand_braket(&mut self, once: bool) -> Result<Expansion<'a>, ParseError> {
        let left = self.consume_arg(&[])?.tokens;
        let middle = self.consume_arg(&[])?.tokens;
        let middle_double = self.consume_arg(&[])?.tokens;
        let right = self.consume_arg(&[])?.tokens;
        let (middle, middle_double): (&'a [_], &'a [_]) = (
            self.arena.alloc_slice_copy(&middle),
            self.arena.alloc_slice_copy(&middle_double),
        );
        let bar = |double| BraketBar {
            double,
            once,
            middle,
            middle_double,
            old_middle: self.macros.get("|"),
            old_middle_double: self.macros.get("\\|"),
        };
        let (single, double) = (self.arena.alloc(bar(false)), self.arena.alloc(bar(true)));

        self.macros.begin_group();
        self.macros.set("|", Some(Macro::BraketBar(single)));
        if !middle_double.is_empty() {
            self.macros.set("\\|", Some(Macro::BraketBar(double)));
        }
        let content = self.consume_arg(&[])?.tokens;
        let mut tokens = self.expand_tokens(&[right, content, left].concat())?;
        self.macros.end_group();
        tokens.reverse();
        Ok(tokens.into())
    }

    pub(super) fn expand_braket_bar(
        &mut self,
        bar: &'a BraketBar<'a>,
    ) -> Result<Expansion<'a>, ParseError> {
        let has_double = !bar.middle_double.is_empty();
        if bar.once {
            self.macros.set("|", bar.old_middle);
            if has_double {
                self.macros.set("\\|", bar.old_middle_double);
            }
        }
        let mut double = bar.double;
        if !double && has_double && self.future()?.text == "|" {
            self.pop_token()?;
            double = true;
        }
        let tokens = if double {
            bar.middle_double
        } else {
            bar.middle
        };
        Ok(tokens.to_vec().into())
    }
}

/// Which dots to use before the given token.
fn dots(next: &str) -> &'static str {
    match next {
        "," => "\\dotsc",
        "+"
        | "="
        | "<"
        | ">"
        | "-"
        | "*"
        | ":"
        | "\\DOTSB"
        | "\\coprod"
        | "\\bigvee"
        | "\\bigwedge"
        | "\\biguplus"
        | "\\bigcap"
        | "\\bigcup"
        | "\\prod"
        | "\\sum"
        | "\\bigotimes"
        | "\\bigoplus"
        | "\\bigodot"
        | "\\bigsqcup"
        | "\\And"
        | "\\longrightarrow"
        | "\\Longrightarrow"
        | "\\longleftarrow"
        | "\\Longleftarrow"
        | "\\longleftrightarrow"
        | "\\Longleftrightarrow"
        | "\\mapsto"
        | "\\longmapsto"
        | "\\hookrightarrow"
        | "\\doteq"
        | "\\mathbin"
        | "\\mathrel"
        | "\\relbar"
        | "\\Relbar"
        | "\\xrightarrow"
        | "\\xleftarrow" => "\\dotsb",
        "\\DOTSI" | "\\int" | "\\oint" | "\\iint" | "\\iiint" | "\\iiiint" | "\\idotsint" => {
            "\\dotsi"
        }
        "\\DOTSX" => "\\dotsx",
        _ if next.starts_with("\\not") => "\\dotsb",
        _ => match data::find_symbol(Mode::Math, next) {
            Some(symbol) if matches!(symbol.group, Group::Bin | Group::Rel) => "\\dotsb",
            _ => "\\dotso",
        },
    }
}

/// Whether dots are followed by a thin space before the given token.
fn has_space_after_dots(next: &str) -> bool {
    matches!(
        next,
        ")" | "]"
            | "\\rbrack"
            | "\\}"
            | "\\rbrace"
            | "\\rangle"
            | "\\rceil"
            | "\\rfloor"
            | "\\rgroup"
            | "\\rmoustache"
            | "\\right"
            | "\\bigr"
            | "\\biggr"
            | "\\Bigr"
            | "\\Biggr"
            | "$"
            | ";"
            | "."
            | ","
    )
}

fn digit(text: &str, base: u32) -> Option<f64> {
    let mut chars = text.chars();
    let digit = chars.next()?.to_digit(base)?;
    chars.next().is_none().then(|| f64::from(digit))
}

/// Same as `\s` in JavaScript.
fn is_js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
