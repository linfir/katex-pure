//! What functions do once their arguments are parsed.

use super::Parser;
use crate::{error::ParseError, parse_node::ParseNode, token::Token};

/// How a function was called.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    pub name: &'a str,
    /// `None` for the replacement of an infix operator.
    pub token: Option<Token<'a>>,
    /// Token at which the enclosing expression ends.
    pub break_on: Option<&'static str>,
}

impl<'a> Parser<'a> {
    pub(super) fn call_function(
        &mut self,
        call: Call<'a>,
        _args: &[ParseNode<'a>],
        _opt_args: &[Option<ParseNode<'a>>],
    ) -> Result<ParseNode<'a>, ParseError> {
        if self.gullet.run_assignment(call.name)? {
            return Ok(ParseNode::Internal);
        }
        match call.name {
            "\\relax" => Ok(ParseNode::Internal),
            name => Err(ParseError::new(format!("{name} is not implemented"))),
        }
    }
}
