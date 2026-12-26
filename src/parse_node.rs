//! Nodes of the parse tree, allocated in an arena.
//!
//! Unlike in KaTeX, only the nodes whose HTML depends on the mode record it,
//! and only the nodes that errors can point to have a location.

use crate::{
    data::{Group, Mode},
    token::SourceLocation,
    units::Measurement,
};

pub type Loc<'a> = Option<&'a SourceLocation<'a>>;
pub type Nodes<'a> = &'a [ParseNode<'a>];

#[derive(Clone, Copy, Debug)]
pub enum ParseNode<'a> {
    Symbol(Symbol<'a>),
    OrdGroup(OrdGroup<'a>),
    /// At least one of `sup` and `sub` is set.
    SupSub {
        base: Option<&'a ParseNode<'a>>,
        sup: Option<&'a ParseNode<'a>>,
        sub: Option<&'a ParseNode<'a>>,
    },
    Accent(&'a Accent<'a>),
    Op(Op<'a>),
    OperatorName {
        body: Nodes<'a>,
        limits: bool,
        always_handle_sup_sub: bool,
    },
    /// An operator such as `\over`, until its group is complete.
    Infix(&'a Infix<'a>),
    /// A command that produces nothing, such as `\def` or `\relax`.
    Internal,
    Text {
        body: Nodes<'a>,
    },
    Color {
        color: &'a str,
        body: Nodes<'a>,
    },
    Styling {
        body: Nodes<'a>,
        style: Style,
        reset_font: bool,
    },
    Verb {
        body: &'a str,
        star: bool,
    },
    Tag {
        body: Nodes<'a>,
        tag: Nodes<'a>,
    },

    // Arguments of functions.
    ColorToken(&'a str),
    Raw(&'a str),
    Url(&'a str),
    Size {
        value: Measurement,
        /// The argument was `{}`.
        is_blank: bool,
    },
}

// Nodes are copied around, so box the variants that would make them larger.
const _: () = assert!(size_of::<ParseNode>() <= 40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Display,
    Text,
    Script,
    ScriptScript,
}

#[derive(Clone, Copy, Debug)]
pub struct Symbol<'a> {
    pub text: &'a str,
    pub loc: Loc<'a>,
    pub group: Group,
    pub mode: Mode,
}

#[derive(Clone, Copy, Debug)]
pub struct OrdGroup<'a> {
    pub body: Nodes<'a>,
    pub loc: Loc<'a>,
    /// From `\begingroup`, which does not affect spacing.
    pub semisimple: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Accent<'a> {
    pub label: &'a str,
    pub base: ParseNode<'a>,
    pub loc: Loc<'a>,
    pub is_stretchy: bool,
    pub is_shifty: bool,
    pub mode: Mode,
}

#[derive(Clone, Copy, Debug)]
pub struct Op<'a> {
    pub content: OpContent<'a>,
    pub mode: Mode,
    pub limits: bool,
    pub always_handle_sup_sub: bool,
    pub suppress_base_shift: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum OpContent<'a> {
    /// A symbol such as `\sum`.
    Symbol(&'a str),
    /// A name in roman letters such as `\sin`.
    Name(&'a str),
    Body(Nodes<'a>),
}

#[derive(Clone, Copy, Debug)]
pub struct Infix<'a> {
    /// Function to call with both sides of the operator.
    pub replace_with: &'static str,
    /// Thickness of the bar, for `\above`.
    pub size: Option<Measurement>,
    pub loc: Option<SourceLocation<'a>>,
}

impl<'a> From<Nodes<'a>> for ParseNode<'a> {
    fn from(body: Nodes<'a>) -> Self {
        ParseNode::OrdGroup(OrdGroup {
            body,
            loc: None,
            semisimple: false,
        })
    }
}
