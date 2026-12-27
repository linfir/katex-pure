//! The "gullet", where macros are expanded until only non-macro tokens remain.
//! Port of KaTeX's `MacroExpander.ts`.
//!
//! KaTeX shares token objects, so changing a token also changes the macro body it came from.
//! Tokens are values here, and macro bodies never change.

mod assignments;
mod builtins;
mod namespace;

use std::borrow::Cow;

use builtins::BraketBar;
pub use builtins::Builtin;
use bumpalo::Bump;
pub use namespace::Namespace;

use crate::{
    data::{self, Mode},
    error::ParseError,
    lexer::{Catcode, Lexer},
    options::Options,
    token::{SourceLocation, Token},
};

#[derive(Clone, Copy, Debug)]
pub enum Macro<'a> {
    /// Body to tokenize at each use.
    Text(&'a str),
    Tokens(&'a TokenMacro<'a>),
    Builtin(Builtin),
    /// Meaning of `|` and `\|` inside `\Set` and similar commands.
    BraketBar(&'a BraketBar<'a>),
}

#[derive(Debug, Default)]
pub struct TokenMacro<'a> {
    /// In reverse order.
    pub tokens: &'a [Token<'a>],
    pub num_args: usize,
    /// Tokens expected before the first argument, then after each one.
    /// Empty if the macro was not defined by `\def`.
    pub delimiters: &'a [&'a [&'a str]],
    /// Used by `\let`.
    pub unexpandable: bool,
}

/// What a macro expands to, before its arguments are replaced.
struct Expansion<'a> {
    /// In reverse order.
    tokens: Cow<'a, [Token<'a>]>,
    num_args: usize,
    delimiters: &'a [&'a [&'a str]],
    unexpandable: bool,
}

pub struct MacroArg<'a> {
    /// In reverse order.
    pub tokens: Vec<Token<'a>>,
    pub start: Token<'a>,
    pub end: Token<'a>,
}

pub struct MacroExpander<'a> {
    arena: &'a Bump,
    options: &'a Options,
    expansion_count: usize,
    /// Number of tokens that expansions may still produce.
    token_budget: usize,
    /// Number of macros being run, one inside another.
    depth: usize,
    next_lexer_id: u32,
    pub lexer: Lexer<'a>,
    pub macros: Namespace<'a>,
    /// Upcoming tokens, in reverse order.
    stack: Vec<Token<'a>>,
    /// An unused vector, kept to avoid allocating new ones.
    spare: Vec<Token<'a>>,
    pub mode: Mode,
}

/// Limit on nested macro runs, to protect the stack.
const MAX_DEPTH: usize = 100;

/// Limit on the tokens produced by expansions in a render.
/// Without it, `#1#1` in a loop doubles the tokens at each expansion.
const MAX_TOKENS: usize = 1 << 22;

impl<'a> MacroExpander<'a> {
    pub fn new(arena: &'a Bump, input: &'a str, options: &'a Options, mode: Mode) -> Self {
        let mut macros = Namespace::default();
        for (name, body) in &options.macros {
            macros.set(name, Some(Macro::Text(body)));
        }
        MacroExpander {
            arena,
            options,
            expansion_count: 0,
            token_budget: MAX_TOKENS,
            depth: 0,
            next_lexer_id: 1,
            lexer: Lexer::new(input, 0, options.strict),
            macros,
            stack: Vec::with_capacity(32),
            spare: Vec::with_capacity(32),
            mode,
        }
    }

    /// The next token, unexpanded, without consuming it.
    pub fn future(&mut self) -> Result<Token<'a>, ParseError> {
        if let Some(token) = self.stack.last() {
            return Ok(*token);
        }
        let token = self.lexer.lex()?;
        self.stack.push(token);
        Ok(token)
    }

    /// Consume the next token, unexpanded.
    pub fn pop_token(&mut self) -> Result<Token<'a>, ParseError> {
        match self.stack.pop() {
            Some(token) => Ok(token),
            None => self.lexer.lex(),
        }
    }

    pub fn push_token(&mut self, token: Token<'a>) {
        self.stack.push(token);
    }

    /// Push tokens given in reverse order.
    pub fn push_tokens(&mut self, tokens: &[Token<'a>]) {
        self.stack.extend_from_slice(tokens);
    }

    /// Find an argument without expanding it, and push it back followed by an `EOF`.
    /// Returns its location, or `None` if an optional argument is missing.
    pub fn scan_argument(&mut self, is_optional: bool) -> Result<Option<Token<'a>>, ParseError> {
        let (start, arg) = if is_optional {
            self.consume_spaces()?;
            if self.future()?.text != "[" {
                return Ok(None);
            }
            (self.pop_token()?, self.consume_arg(&["]"])?)
        } else {
            let arg = self.consume_arg(&[])?;
            (arg.start, arg)
        };
        self.push_token(Token::new(Token::EOF, arg.end.loc));
        self.push_tokens(&arg.tokens);
        self.spare = arg.tokens;
        let loc = SourceLocation::range(start.loc, arg.end.loc);
        Ok(Some(Token::new("", loc)))
    }

    pub fn consume_spaces(&mut self) -> Result<(), ParseError> {
        while self.future()?.text == " " {
            self.stack.pop();
        }
        Ok(())
    }

    /// An empty vector, which may have some capacity.
    fn take_spare(&mut self) -> Vec<Token<'a>> {
        let mut tokens = std::mem::take(&mut self.spare);
        tokens.clear();
        tokens
    }

    /// Consume a macro argument.
    /// It ends at the given delimiters, or is a single token or group if there are none.
    pub fn consume_arg(&mut self, delims: &[&str]) -> Result<MacroArg<'a>, ParseError> {
        let is_delimited = !delims.is_empty();
        if !is_delimited {
            self.consume_spaces()?;
        }
        let start = self.future()?;
        let mut tokens = self.take_spare();
        let mut depth = 0;
        let mut matched = 0;
        let end = loop {
            let token = self.pop_token()?;
            tokens.push(token);
            match token.text {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == -1 {
                        return Err(ParseError::at("Extra }", token.loc));
                    }
                }
                Token::EOF => {
                    let expected = delims.get(matched).unwrap_or(&"}");
                    return Err(ParseError::at(
                        format!(
                            "Unexpected end of input in a macro argument, expected '{expected}'"
                        ),
                        token.loc,
                    ));
                }
                _ => {}
            }
            if is_delimited {
                let delim = delims[matched];
                if (depth == 0 || (depth == 1 && delim == "{")) && token.text == delim {
                    matched += 1;
                    if matched == delims.len() {
                        tokens.truncate(tokens.len() - matched);
                        break token;
                    }
                } else {
                    matched = 0;
                }
            } else if depth == 0 {
                break token;
            }
        };
        // Remove the braces around the argument.
        if start.text == "{" && tokens.last().is_some_and(|token| token.text == "}") {
            tokens.pop();
            tokens.remove(0);
        }
        tokens.reverse();
        Ok(MacroArg { tokens, start, end })
    }

    /// Consume arguments, in the format of `TokenMacro::delimiters`.
    fn consume_args(
        &mut self,
        num_args: usize,
        delimiters: &[&[&str]],
    ) -> Result<Vec<Vec<Token<'a>>>, ParseError> {
        for delim in delimiters.first().copied().unwrap_or_default() {
            let token = self.pop_token()?;
            if token.text != *delim {
                return Err(ParseError::at(
                    "Use of the macro doesn't match its definition",
                    token.loc,
                ));
            }
        }
        let mut args = Vec::new();
        for i in 0..num_args {
            let delims = delimiters.get(i + 1).copied().unwrap_or_default();
            args.push(self.consume_arg(delims)?.tokens);
        }
        Ok(args)
    }

    fn count_expansions(&mut self, amount: usize) -> Result<(), ParseError> {
        self.expansion_count = self.expansion_count.saturating_add(amount);
        if self.expansion_count > self.options.max_expand {
            return Err(too_many_expansions());
        }
        Ok(())
    }

    /// Replace the next token by its expansion.
    /// Returns false, and changes nothing, if it cannot be expanded.
    ///
    /// With `expandable_only`, undefined commands are an error,
    /// and tokens copied by `\let` from an unexpandable one are left alone.
    pub fn expand_once(&mut self, expandable_only: bool) -> Result<bool, ParseError> {
        let top = self.pop_token()?;
        let name = top.text;
        let expansion = if top.noexpand {
            None
        } else {
            // Each run counts as an expansion once it ends, so this would fail anyway.
            if self.depth > self.options.max_expand.min(MAX_DEPTH) {
                return Err(too_many_expansions());
            }
            self.depth += 1;
            let expansion = self.expansion_of(name)?;
            self.depth -= 1;
            expansion
        };
        let expansion = match expansion {
            Some(expansion) if !(expandable_only && expansion.unexpandable) => expansion,
            other => {
                if expandable_only
                    && other.is_none()
                    && name.starts_with('\\')
                    && !self.is_defined(name)
                {
                    return Err(ParseError::new(format!(
                        "Undefined control sequence: {name}"
                    )));
                }
                self.push_token(top);
                return Ok(false);
            }
        };
        self.count_expansions(1)?;
        let args = self.consume_args(expansion.num_args, expansion.delimiters)?;
        let len = self.stack.len();
        if args.is_empty() {
            self.push_tokens(&expansion.tokens);
        } else {
            let tokens = replace_placeholders(&expansion.tokens, &args, self.token_budget)?;
            self.stack.extend(tokens.into_iter().rev());
        }
        if let Cow::Owned(tokens) = expansion.tokens {
            self.spare = tokens;
        }
        self.token_budget = self
            .token_budget
            .checked_sub(self.stack.len() - len)
            .ok_or_else(too_many_expansions)?;
        Ok(true)
    }

    /// Expand the next token once if possible, then return the next token.
    pub fn expand_after_future(&mut self) -> Result<Token<'a>, ParseError> {
        self.expand_once(false)?;
        self.future()
    }

    /// Expand until the next token is unexpandable, and consume it.
    pub fn expand_next_token(&mut self) -> Result<Token<'a>, ParseError> {
        while self.expand_once(false)? {}
        let mut token = self.pop_token()?;
        if token.treat_as_relax {
            token.text = "\\relax";
        }
        Ok(token)
    }

    /// Fully expand tokens given in reverse order.
    /// The result is in normal order.
    pub fn expand_tokens(&mut self, tokens: &[Token<'a>]) -> Result<Vec<Token<'a>>, ParseError> {
        let mut output = Vec::new();
        let old_len = self.stack.len();
        self.push_tokens(tokens);
        while self.stack.len() > old_len {
            if !self.expand_once(true)? {
                let mut token = self.pop_token()?;
                if token.treat_as_relax {
                    token.noexpand = false;
                    token.treat_as_relax = false;
                }
                output.push(token);
            }
        }
        // Prevents an exponential blowup from linearly many \edef.
        self.count_expansions(output.len())?;
        Ok(output)
    }

    /// Fully expand a macro into a string, if it is defined.
    pub fn expand_macro_as_text(&mut self, name: &'a str) -> Result<Option<String>, ParseError> {
        if !self.macros.has(name) {
            return Ok(None);
        }
        let tokens = self.expand_tokens(&[Token::new(name, None)])?;
        Ok(Some(tokens.iter().map(|token| token.text).collect()))
    }

    /// Run a macro definition, without consuming its arguments.
    fn expansion_of(&mut self, name: &str) -> Result<Option<Expansion<'a>>, ParseError> {
        let Some(definition) = self.macros.get(name) else {
            return Ok(None);
        };
        if self
            .lexer
            .catcode(name)
            .is_some_and(|catcode| catcode != Catcode::Active)
        {
            return Ok(None);
        }
        Ok(Some(match definition {
            Macro::Text(body) => self.tokenize(body)?,
            Macro::Tokens(m) => Expansion {
                tokens: Cow::Borrowed(m.tokens),
                num_args: m.num_args,
                delimiters: m.delimiters,
                unexpandable: m.unexpandable,
            },
            Macro::Builtin(builtin) => self.run_builtin(builtin)?,
            Macro::BraketBar(bar) => self.expand_braket_bar(bar)?,
        }))
    }

    fn tokenize(&mut self, body: &'a str) -> Result<Expansion<'a>, ParseError> {
        let id = self.next_lexer_id;
        self.next_lexer_id += 1;
        let mut lexer = Lexer::new(body, id, self.options.strict);
        let mut tokens = self.take_spare();
        loop {
            let token = lexer.lex()?;
            if token.is_eof() {
                break;
            }
            tokens.push(token);
        }
        tokens.reverse();
        Ok(Expansion {
            num_args: count_placeholders(body),
            ..Expansion::from(tokens)
        })
    }

    /// Whether a name is a macro, a function, a symbol or a special command.
    pub fn is_defined(&self, name: &str) -> bool {
        self.macros.has(name)
            || data::find_function(name).is_some()
            || data::find_symbol(Mode::Math, name).is_some()
            || data::find_symbol(Mode::Text, name).is_some()
            || matches!(name, "^" | "_" | "\\limits" | "\\nolimits")
    }

    pub fn is_expandable(&self, name: &str) -> bool {
        match self.macros.get(name) {
            Some(Macro::Tokens(m)) => !m.unexpandable,
            Some(_) => true,
            None => data::find_function(name).is_some_and(|spec| !spec.primitive),
        }
    }
}

impl<'a> From<Vec<Token<'a>>> for Expansion<'a> {
    /// Tokens in reverse order.
    fn from(tokens: Vec<Token<'a>>) -> Self {
        Expansion {
            tokens: Cow::Owned(tokens),
            num_args: 0,
            delimiters: &[],
            unexpandable: false,
        }
    }
}

fn too_many_expansions() -> ParseError {
    ParseError::new("Too many expansions: infinite loop or need to increase maxExpand setting")
}

/// Replace `#1` to `#9` by the arguments and `##` by `#`.
/// The inputs are in reverse order, and the output in normal order.
fn replace_placeholders<'a>(
    body: &[Token<'a>],
    args: &[Vec<Token<'a>>],
    max_len: usize,
) -> Result<Vec<Token<'a>>, ParseError> {
    let mut output = Vec::with_capacity(body.len());
    let mut tokens = body.iter().rev();
    while let Some(token) = tokens.next() {
        if token.text != "#" {
            output.push(*token);
            continue;
        }
        let Some(number) = tokens.next() else {
            return Err(ParseError::at(
                "Incomplete placeholder at end of macro body",
                token.loc,
            ));
        };
        if number.text == "#" {
            output.push(*number);
            continue;
        }
        // KaTeX crashes if the number is valid but larger than the number of arguments.
        let arg = parse_arg_number(number.text).and_then(|n| args.get(n - 1));
        let Some(arg) = arg else {
            return Err(ParseError::at("Not a valid argument number", number.loc));
        };
        if output.len() + arg.len() > max_len {
            return Err(too_many_expansions());
        }
        output.extend(arg.iter().rev());
    }
    Ok(output)
}

/// Parse a digit from 1 to 9.
fn parse_arg_number(text: &str) -> Option<usize> {
    match text.as_bytes() {
        [c @ b'1'..=b'9'] => Some(usize::from(c - b'0')),
        _ => None,
    }
}

/// Number of arguments of a macro given by its text.
fn count_placeholders(body: &str) -> usize {
    const NAMES: [&str; 9] = ["#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9"];
    if !body.contains('#') {
        return 0;
    }
    let stripped = if body.contains("##") {
        Cow::Owned(body.replace("##", ""))
    } else {
        Cow::Borrowed(body)
    };
    (1..)
        .take_while(|&n| match NAMES.get(n - 1) {
            Some(name) => stripped.contains(name),
            None => stripped.contains(&format!("#{n}")),
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run the expander alone, with groups and assignments, and join the tokens.
    fn expand_in(input: &str, options: &Options, mode: Mode) -> Result<String, String> {
        let arena = Bump::new();
        let mut gullet = MacroExpander::new(&arena, input, options, mode);
        let mut output = String::new();
        loop {
            let token = gullet.expand_next_token().map_err(|e| e.to_string())?;
            if gullet
                .run_assignment(token.text)
                .map_err(|e| e.to_string())?
            {
                continue;
            }
            match token.text {
                Token::EOF => return Ok(output),
                "{" => gullet.macros.begin_group(),
                "}" => gullet.macros.end_group(),
                _ => {}
            }
            output.push_str(token.text);
        }
    }

    fn expand(input: &str) -> Result<String, String> {
        expand_in(input, &Options::default(), Mode::Math)
    }

    #[track_caller]
    fn check(input: &str, expected: &str) {
        assert_eq!(expand(input).unwrap(), expected);
    }

    #[track_caller]
    fn check_error(input: &str, expected: &str) {
        assert_eq!(
            expand(input).unwrap_err(),
            format!("KaTeX parse error: {expected}")
        );
    }

    #[test]
    fn definitions() {
        check("\\def\\a#1#2{#2#1}\\a x{yz}", "yzx");
        check("\\def\\a#1,#2;{[#2|#1]}\\a x,y;", "[y|x]");
        check("\\def\\a#1#{<#1>}\\a x{y}", "<x>{y}");
        check("\\def\\a{x}\\edef\\b{\\a}\\def\\a{y}\\a\\b", "yx");
        check("\\newcommand{\\a}[1]{(#1)}\\a x", "(x)");
        check("\\def\\a{x}\\providecommand\\a{y}\\a", "x");
    }

    #[test]
    fn scoping() {
        check("\\def\\a{x}{\\def\\a{y}\\a}\\a", "{y}x");
        check("\\def\\a{x}{\\gdef\\a{y}}\\a", "{}y");
        check("{\\def\\a{x}\\global\\def\\a{y}\\def\\a{z}\\a}\\a", "{z}y");
        check("{\\global\\let\\a=x}\\a", "{}x");
        // KaTeX fails the second time.
        check("\\def\\a{\\global\\let\\b=x}\\a\\a\\b", "x");
    }

    #[test]
    fn let_keeps_the_meaning() {
        check("\\def\\a{x}\\let\\b\\a\\def\\a{y}\\b", "x");
        check("\\let\\a=\\frac\\def\\frac{x}\\a\\frac", "\\fracx");
        check("\\futurelet\\a\\b c\\a", "\\bcc");
    }

    #[test]
    fn builtins() {
        check("\\dots+\\dots,\\dots x", "\\@cdots+\\ldots,\\ldotsx");
        check("\\char`a\\char\"1F", "\\@char{97}\\@char{31}");
        check("\\@ifstar{x}{y}*\\@ifstar{x}{y}z", "xyz");
        check(
            "\\set{x|y|z}",
            "\\{\\mskip+3mu\\relaxx\\midy|z\\mskip+3mu\\relax\\}",
        );
        let text = expand_in("\\TextOrMath{x}{y}", &Options::default(), Mode::Text);
        assert_eq!(text.unwrap(), "x");
    }

    #[test]
    fn errors() {
        check_error(
            "\\def{",
            "Expected a control sequence at position 5: \\def{\u{332}",
        );
        check_error("\\def\\a#2{}", "Argument number \"2\" out of order");
        check_error(
            "\\def\\a#1{#2}\\a x",
            "Not a valid argument number at position 11: \\def\\a#1{#2\u{332}}\\a x",
        );
        check_error("\\def\\a##{x}", "Invalid argument number \"#\"");
        check_error("\\edef\\a{\\b}", "Undefined control sequence: \\b");
        check_error(
            "\\newcommand\\frac{}",
            "\\newcommand{\\frac} attempting to redefine \\frac; use \\renewcommand",
        );
    }

    #[test]
    fn hostile_inputs_fail() {
        let message = "Too many expansions: infinite loop or need to increase maxExpand setting";
        check_error("\\def\\a{\\a}\\a", message);
        check_error("\\def\\a#1{\\a{#1#1}}\\a{xx}", message);
        check_error(&"\\expandafter".repeat(100_000), message);
        // The limits hold even without maxExpand.
        let options = Options {
            max_expand: usize::MAX,
            ..Options::default()
        };
        for input in ["\\def\\a{x\\a}\\a", &"\\expandafter".repeat(100_000)] {
            assert!(expand_in(input, &options, Mode::Math).is_err());
        }
    }
}
