//! Builds a parse tree from the tokens of the macro expander.
//! Port of KaTeX's `Parser.ts`.

mod arguments;
mod cd;
mod environments;
mod functions;
mod html;
mod symbols;

use std::fmt;

use arguments::Args;
use bumpalo::{Bump, collections::Vec as BumpVec};
use functions::Call;

use crate::{
    data::{self, Group, Mode},
    error::ParseError,
    gullet::{Macro, MacroExpander},
    options::Options,
    parse_node::{Loc, Nodes, OrdGroup, ParseNode, Symbol},
    token::{SourceLocation, Token},
};

/// Limit on nested groups, to protect the stack.
const MAX_NESTING: usize = 100;

/// Role of a group, for error messages.
#[derive(Clone, Copy, Debug)]
enum GroupName<'a> {
    Atom,
    Superscript,
    Subscript,
    /// Argument of the given function.
    Argument(&'a str),
}

impl fmt::Display for GroupName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GroupName::Atom => f.write_str("atom"),
            GroupName::Superscript => f.write_str("superscript"),
            GroupName::Subscript => f.write_str("subscript"),
            GroupName::Argument(func) => write!(f, "argument to '{func}'"),
        }
    }
}

struct Parser<'a> {
    arena: &'a Bump,
    options: &'a Options,
    /// Also holds the current mode.
    gullet: MacroExpander<'a>,
    /// Next token, fully expanded, if already fetched.
    next_token: Option<Token<'a>>,
    nesting: usize,
    /// Number of open `\left`, to check `\middle`.
    left_depth: usize,
}

/// Parse a whole input. Port of KaTeX's `parseTree.ts`.
pub fn parse<'a>(
    arena: &'a Bump,
    input: &'a str,
    options: &'a Options,
) -> Result<Nodes<'a>, ParseError> {
    let mut parser = Parser::new(arena, input, options);
    parser.gullet.macros.set("\\df@tag", None);
    let body = parser.parse()?;
    for name in ["\\current@color", "\\color"] {
        parser.gullet.macros.set(name, None);
    }

    // Defined by \tag.
    if !parser.gullet.macros.has("\\df@tag") {
        return Ok(body);
    }
    if !options.display_mode {
        return Err(ParseError::new("\\tag works only in display equations"));
    }
    let tag = parser.subparse(&[Token::new("\\df@tag", None)])?;
    Ok(arena.alloc_slice_copy(&[ParseNode::Tag { body, tag }]))
}

impl<'a> Parser<'a> {
    fn new(arena: &'a Bump, input: &'a str, options: &'a Options) -> Self {
        Parser {
            arena,
            options,
            gullet: MacroExpander::new(arena, input, options, Mode::Math),
            next_token: None,
            nesting: 0,
            left_depth: 0,
        }
    }

    /// The next token, fully expanded, without consuming it.
    fn fetch(&mut self) -> Result<Token<'a>, ParseError> {
        if let Some(token) = self.next_token {
            return Ok(token);
        }
        let token = self.gullet.expand_next_token()?;
        self.next_token = Some(token);
        Ok(token)
    }

    /// Discard the token returned by `fetch`.
    fn consume(&mut self) {
        self.next_token = None;
    }

    fn consume_spaces(&mut self) -> Result<(), ParseError> {
        while self.fetch()?.text == " " {
            self.consume();
        }
        Ok(())
    }

    /// Fail unless the next token is the given one.
    fn check_next(&mut self, text: &str) -> Result<(), ParseError> {
        let token = self.fetch()?;
        if token.text == text {
            return Ok(());
        }
        Err(ParseError::at(
            format!("Expected '{text}', got '{}'", token.text),
            token.loc,
        ))
    }

    /// Consume the next token, which must be the given one.
    fn expect(&mut self, text: &str) -> Result<(), ParseError> {
        self.check_next(text)?;
        self.consume();
        Ok(())
    }

    fn alloc_loc(&self, loc: Option<SourceLocation<'a>>) -> Loc<'a> {
        loc.map(|loc| &*self.arena.alloc(loc))
    }

    fn parse(&mut self) -> Result<Nodes<'a>, ParseError> {
        self.gullet.macros.begin_group();
        if self.options.color_is_text_color {
            let macros = &mut self.gullet.macros;
            macros.set("\\color", Some(Macro::Text("\\textcolor")));
        }
        let body = self.parse_expression(false, None)?;
        self.expect(Token::EOF)?;
        // Closes the groups that \begingroup in a macro may leave open too.
        self.gullet.macros.end_groups();
        Ok(body)
    }

    /// Parse tokens, given in reverse order, as an expression of their own.
    fn subparse(&mut self, tokens: &[Token<'a>]) -> Result<Nodes<'a>, ParseError> {
        let next_token = self.next_token.take();
        self.gullet.push_token(Token::new("}", None));
        self.gullet.push_tokens(tokens);
        let body = self.parse_expression(false, None)?;
        self.expect("}")?;
        self.next_token = next_token;
        Ok(body)
    }

    /// Parse atoms until something that ends the expression, which is left in place.
    ///
    /// `break_on_infix` stops at an infix operator, for functions that bind tighter.
    /// `break_on` is a token that ends the expression, besides the usual ones.
    fn parse_expression(
        &mut self,
        break_on_infix: bool,
        break_on: Option<&'static str>,
    ) -> Result<Nodes<'a>, ParseError> {
        let mut body = BumpVec::new_in(self.arena);
        loop {
            if self.gullet.mode == Mode::Math {
                self.consume_spaces()?;
            }
            let text = self.fetch()?.text;
            if matches!(text, "}" | "\\endgroup" | "\\end" | "\\right" | "&")
                || break_on == Some(text)
                || (break_on_infix && data::find_function(text).is_some_and(|spec| spec.infix))
            {
                break;
            }
            match self.parse_atom(break_on)? {
                None => break,
                Some(ParseNode::Internal) => {}
                Some(atom) => body.push(atom),
            }
        }
        if self.gullet.mode == Mode::Text {
            self.form_ligatures(&mut body);
        }
        self.replace_infix(body.into_bump_slice())
    }

    /// Turn an infix operator such as `\over` into a call to a function such as `\frac`.
    fn replace_infix(&mut self, body: Nodes<'a>) -> Result<Nodes<'a>, ParseError> {
        let mut operators = body.iter().enumerate().filter_map(|(i, node)| match node {
            ParseNode::Infix(infix) => Some((i, *infix)),
            _ => None,
        });
        let Some((index, infix)) = operators.next() else {
            return Ok(body);
        };
        if let Some((_, second)) = operators.next() {
            return Err(ParseError::at(
                "only one infix operator per group",
                second.loc,
            ));
        }
        let side = |nodes: Nodes<'a>| match nodes {
            [group @ ParseNode::OrdGroup(_)] => *group,
            _ => ParseNode::from(nodes),
        };
        let numer = side(&body[..index]);
        let denom = side(&body[index + 1..]);
        let call = Call {
            name: infix.replace_with,
            token: None,
            break_on: None,
        };
        let node = if infix.replace_with == "\\\\abovefrac" {
            self.call_function(call, &[numer, body[index], denom], &[])?
        } else {
            self.call_function(call, &[numer, denom], &[])?
        };
        Ok(self.arena.alloc_slice_copy(&[node]))
    }

    /// Parse a group with optional superscript and subscript.
    fn parse_atom(
        &mut self,
        break_on: Option<&'static str>,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        let mut base = self.parse_group(GroupName::Atom, break_on)?;
        // Scripts after an internal node go to an empty base, at the next call.
        if matches!(base, Some(ParseNode::Internal)) || self.gullet.mode == Mode::Text {
            return Ok(base);
        }

        let mut sup = None;
        let mut sub = None;
        loop {
            self.consume_spaces()?;
            let token = self.fetch()?;
            match token.text {
                "\\limits" | "\\nolimits" => {
                    set_limits(&mut base, token)?;
                    self.consume();
                }
                "^" | "'" if sup.is_some() => {
                    return Err(ParseError::at("Double superscript", token.loc));
                }
                "_" if sub.is_some() => {
                    return Err(ParseError::at("Double subscript", token.loc));
                }
                "^" => sup = Some(self.parse_script(GroupName::Superscript)?),
                "_" => sub = Some(self.parse_script(GroupName::Subscript)?),
                "'" => sup = Some(self.parse_primes()?),
                text => {
                    let Some(is_sub) = find_script(text).map(|script| script.is_sub) else {
                        break;
                    };
                    let script = self.parse_unicode_scripts(is_sub)?;
                    *(if is_sub { &mut sub } else { &mut sup }) = Some(script);
                }
            }
        }

        if sup.is_none() && sub.is_none() {
            return Ok(base);
        }
        let alloc = |node: Option<ParseNode<'a>>| node.map(|node| &*self.arena.alloc(node));
        Ok(Some(ParseNode::SupSub {
            base: alloc(base),
            sup: alloc(sup),
            sub: alloc(sub),
        }))
    }

    /// Parse `^` or `_` and the group that follows.
    fn parse_script(&mut self, name: GroupName<'a>) -> Result<ParseNode<'a>, ParseError> {
        let token = self.fetch()?;
        self.consume();
        self.consume_spaces()?;
        loop {
            match self.parse_group(name, None)? {
                // Skip commands such as \relax.
                Some(ParseNode::Internal) => {}
                Some(group) => return Ok(group),
                None => {
                    return Err(ParseError::at(
                        format!("Expected group after '{}'", token.text),
                        token.loc,
                    ));
                }
            }
        }
    }

    /// Parse primes, and the superscript that may follow, as one superscript.
    fn parse_primes(&mut self) -> Result<ParseNode<'a>, ParseError> {
        let prime = ParseNode::Symbol(Symbol {
            text: "\\prime",
            loc: None,
            group: Group::Textord,
            mode: self.gullet.mode,
        });
        let mut body = BumpVec::new_in(self.arena);
        while self.fetch()?.text == "'" {
            body.push(prime);
            self.consume();
        }
        if self.fetch()?.text == "^" {
            body.push(self.parse_script(GroupName::Superscript)?);
        }
        Ok(ParseNode::from(body.into_bump_slice() as Nodes))
    }

    /// Parse consecutive Unicode superscripts, or subscripts, as one script.
    fn parse_unicode_scripts(&mut self, is_sub: bool) -> Result<ParseNode<'a>, ParseError> {
        let mut tokens = Vec::new();
        while let Some(script) = find_script(self.fetch()?.text)
            && script.is_sub == is_sub
        {
            let text = self.arena.alloc_str(script.plain.encode_utf8(&mut [0; 4]));
            tokens.push(Token::new(text, None));
            self.consume();
        }
        tokens.reverse();
        Ok(ParseNode::from(self.subparse(&tokens)?))
    }

    /// Parse a group in braces, a function with its arguments, or a symbol.
    /// Returns `None` if there is none of these.
    fn parse_group(
        &mut self,
        name: GroupName<'a>,
        break_on: Option<&'static str>,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        let token = self.fetch()?;
        if self.nesting >= MAX_NESTING {
            return Err(ParseError::at("Too many nested groups", token.loc));
        }
        self.nesting += 1;
        let node = match token.text {
            "{" => Some(self.parse_braces(token, "}")?),
            "\\begingroup" => Some(self.parse_braces(token, "\\endgroup")?),
            _ => match self.parse_function(name, break_on)? {
                Some(node) => Some(node),
                None => match self.parse_symbol()? {
                    Some(node) => Some(node),
                    None => self.parse_undefined(token)?,
                },
            },
        };
        self.nesting -= 1;
        Ok(node)
    }

    fn parse_braces(
        &mut self,
        start: Token<'a>,
        end: &'static str,
    ) -> Result<ParseNode<'a>, ParseError> {
        self.consume();
        self.gullet.macros.begin_group();
        let body = self.parse_expression(false, Some(end))?;
        let last = self.fetch()?;
        self.expect(end)?;
        self.gullet.macros.end_group();
        Ok(ParseNode::OrdGroup(OrdGroup {
            body,
            loc: self.alloc_loc(SourceLocation::range(start.loc, last.loc)),
            semisimple: end == "\\endgroup",
        }))
    }

    /// Parse a function and its arguments, or return `None` if the next token is not a function.
    fn parse_function(
        &mut self,
        name: GroupName<'a>,
        break_on: Option<&'static str>,
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        let token = self.fetch()?;
        let func = token.text;
        let Some(spec) = data::find_function(func) else {
            return Ok(None);
        };
        self.consume();

        let mode = self.gullet.mode;
        let error = if !matches!(name, GroupName::Atom) && !spec.allowed_in_argument {
            format!("Got function '{func}' with no arguments as {name}")
        } else if mode == Mode::Text && !spec.allowed_in_text {
            format!("Can't use function '{func}' in text mode")
        } else if mode == Mode::Math && !spec.allowed_in_math {
            format!("Can't use function '{func}' in math mode")
        } else {
            let Args { args, opt_args } = self.parse_arguments(func, spec)?;
            let call = Call {
                name: func,
                token: Some(token),
                break_on,
            };
            return self.call_function(call, &args, &opt_args).map(Some);
        };
        Err(ParseError::at(error, token.loc))
    }

    /// Fail on an undefined command, or show its name in the error color.
    /// Returns `None` if the token is not an undefined command.
    fn parse_undefined(&mut self, token: Token<'a>) -> Result<Option<ParseNode<'a>>, ParseError> {
        let text = token.text;
        if !text.starts_with('\\') || matches!(text, "\\limits" | "\\nolimits") {
            return Ok(None);
        }
        if self.options.throw_on_error {
            return Err(ParseError::at(
                format!("Undefined control sequence: {text}"),
                token.loc,
            ));
        }
        self.consume();
        Ok(Some(self.unsupported_command(text)))
    }

    /// Show the name of a command in the error color.
    fn unsupported_command(&self, name: &'a str) -> ParseNode<'a> {
        let node = ParseNode::Text {
            body: self.text_letters(name),
            font: None,
        };
        ParseNode::Color {
            color: &self.options.error_color,
            body: self.arena.alloc_slice_copy(&[node]),
        }
    }

    /// Make a text symbol from each character.
    fn text_letters(&self, text: &'a str) -> Nodes<'a> {
        let mut letters = BumpVec::new_in(self.arena);
        letters.extend(text.char_indices().map(|(i, c)| {
            ParseNode::Symbol(Symbol {
                text: &text[i..i + c.len_utf8()],
                loc: None,
                group: Group::Textord,
                mode: Mode::Text,
            })
        }));
        letters.into_bump_slice()
    }
}

/// Apply `\limits` or `\nolimits` to the operator before it.
fn set_limits(base: &mut Option<ParseNode<'_>>, token: Token<'_>) -> Result<(), ParseError> {
    let value = token.text == "\\limits";
    match base {
        Some(ParseNode::Op(op)) => {
            op.limits = value;
            op.always_handle_sup_sub = true;
        }
        Some(ParseNode::OperatorName {
            limits,
            always_handle_sup_sub,
            ..
        }) => {
            if *always_handle_sup_sub {
                *limits = value;
            }
        }
        _ => {
            return Err(ParseError::at(
                "Limit controls must follow a math operator",
                token.loc,
            ));
        }
    }
    Ok(())
}

/// Meaning of a token that is a Unicode superscript or subscript.
fn find_script(text: &str) -> Option<data::SupOrSub> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then(|| data::sup_or_sub(c))?
}

#[cfg(test)]
mod tests;
