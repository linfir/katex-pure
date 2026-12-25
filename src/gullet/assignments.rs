//! `\def`, `\let` and their variants, from KaTeX's `functions/def.ts`.
//! They are functions of the parser, but only use the expander.

use super::{Macro, MacroExpander, TokenMacro, parse_arg_number};
use crate::{error::ParseError, token::Token};

impl<'a> MacroExpander<'a> {
    /// Run an assignment, or a prefix such as `\global` and the assignment that follows.
    /// Does nothing and returns false if `name` is something else.
    pub fn run_assignment(&mut self, name: &str) -> Result<bool, ParseError> {
        match name {
            "\\def" => self.define(false, false)?,
            "\\gdef" => self.define(true, false)?,
            "\\edef" => self.define(false, true)?,
            "\\xdef" => self.define(true, true)?,
            "\\let" => self.let_command(false)?,
            "\\\\globallet" => self.let_command(true)?,
            "\\futurelet" => self.future_let(false)?,
            "\\\\globalfuture" => self.future_let(true)?,
            "\\global" | "\\\\globallong" => self.prefix(true)?,
            "\\long" => self.prefix(false)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn prefix(&mut self, is_global: bool) -> Result<(), ParseError> {
        let token = loop {
            let token = self.expand_next_token()?;
            if token.text != " " {
                break token;
            }
        };
        let Some(global_name) = global_version(token.text) else {
            return Err(ParseError::at(
                "Invalid token after macro prefix",
                token.loc,
            ));
        };
        self.run_assignment(if is_global { global_name } else { token.text })?;
        Ok(())
    }

    fn define(&mut self, is_global: bool, expand: bool) -> Result<(), ParseError> {
        let name = self.pop_control_sequence()?;

        // The parameters, such as `#1,#2;`, as the delimiters around each number.
        let mut delimiters = vec![Vec::new()];
        let mut insert = None;
        while self.future()?.text != "{" {
            let token = self.pop_token()?;
            match token.text {
                "#" => {
                    let next = self.future()?;
                    if next.text == "{" {
                        // In `#{`, the brace is both a delimiter and the end of the body.
                        insert = Some(next);
                        delimiters.last_mut().unwrap().push("{");
                        break;
                    }
                    let text = self.pop_token()?.text;
                    let Some(number) = parse_arg_number(text) else {
                        return Err(ParseError::new(format!(
                            "Invalid argument number \"{text}\""
                        )));
                    };
                    if number != delimiters.len() {
                        return Err(ParseError::new(format!(
                            "Argument number \"{text}\" out of order"
                        )));
                    }
                    delimiters.push(Vec::new());
                }
                Token::EOF => return Err(ParseError::new("Expected a macro definition")),
                text => delimiters.last_mut().unwrap().push(text),
            }
        }

        let mut body = self.consume_arg(&[])?.tokens;
        if let Some(brace) = insert {
            body.insert(0, brace);
        }
        if expand {
            body = self.expand_tokens(&body)?;
            body.reverse();
        }

        let arena = self.arena;
        let delimiters = arena.alloc_slice_fill_iter(
            delimiters
                .iter()
                .map(|delims| &*arena.alloc_slice_copy(delims)),
        );
        let definition = arena.alloc(TokenMacro {
            tokens: arena.alloc_slice_copy(&body),
            num_args: delimiters.len() - 1,
            delimiters,
            unexpandable: false,
        });
        self.assign(name, Macro::Tokens(definition), is_global);
        Ok(())
    }

    /// `\let\a=\b`
    fn let_command(&mut self, is_global: bool) -> Result<(), ParseError> {
        let name = self.pop_control_sequence()?;
        self.consume_spaces()?;
        let mut token = self.pop_token()?;
        if token.text == "=" {
            token = self.pop_token()?;
            if token.text == " " {
                token = self.pop_token()?;
            }
        }
        self.copy_meaning(name, token, is_global);
        Ok(())
    }

    /// `\futurelet\a\b\c`, which is `\let\a=\c \b\c`
    fn future_let(&mut self, is_global: bool) -> Result<(), ParseError> {
        let name = self.pop_control_sequence()?;
        let middle = self.pop_token()?;
        let token = self.pop_token()?;
        let token = self.copy_meaning(name, token, is_global);
        self.push_token(token);
        self.push_token(middle);
        Ok(())
    }

    /// Give `name` the meaning of `token`.
    /// Returns the token, no longer expandable if it is not a macro.
    fn copy_meaning(&mut self, name: &'a str, mut token: Token<'a>, is_global: bool) -> Token<'a> {
        let definition = self.macros.get(token.text).unwrap_or_else(|| {
            // Do not expand it later, even if a macro gets the same name.
            token.noexpand = true;
            Macro::Tokens(self.arena.alloc(TokenMacro {
                tokens: self.arena.alloc_slice_copy(&[token]),
                unexpandable: !self.is_expandable(token.text),
                ..TokenMacro::default()
            }))
        });
        self.assign(name, definition, is_global);
        token
    }

    fn assign(&mut self, name: &'a str, definition: Macro<'a>, is_global: bool) {
        if is_global {
            self.macros.set_global(name, Some(definition));
        } else {
            self.macros.set(name, Some(definition));
        }
    }

    fn pop_control_sequence(&mut self) -> Result<&'a str, ParseError> {
        let token = self.pop_token()?;
        match token.text {
            "\\" | "{" | "}" | "$" | "&" | "#" | "^" | "_" | Token::EOF => {
                Err(ParseError::at("Expected a control sequence", token.loc))
            }
            name => Ok(name),
        }
    }
}

fn global_version(name: &str) -> Option<&'static str> {
    Some(match name {
        "\\global" => "\\global",
        "\\long" | "\\\\globallong" => "\\\\globallong",
        "\\def" | "\\gdef" => "\\gdef",
        "\\edef" | "\\xdef" => "\\xdef",
        "\\let" => "\\\\globallet",
        "\\futurelet" => "\\\\globalfuture",
        _ => return None,
    })
}
