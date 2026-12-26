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
    AccentUnder {
        label: &'a str,
        base: &'a ParseNode<'a>,
    },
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
        /// `None` keeps the current font.
        font: Option<TextFont>,
    },
    Font {
        body: &'a ParseNode<'a>,
        font: MathFont,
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
    Sizing {
        body: Nodes<'a>,
        /// From 1 for `\tiny` to 11 for `\Huge`.
        size: u8,
    },
    GenFrac(&'a GenFrac<'a>),
    Sqrt {
        body: &'a ParseNode<'a>,
        index: Option<&'a ParseNode<'a>>,
    },
    DelimSizing {
        delim: &'a str,
        /// From 1 for `\big` to 4 for `\Bigg`.
        size: u8,
        class: MathClass,
    },
    LeftRight(&'a LeftRight<'a>),
    /// A `\right`, until it is matched with its `\left`.
    Right {
        delim: &'a str,
        color: Option<&'a str>,
    },
    Middle {
        delim: &'a str,
    },
    Array(&'a Array<'a>),
    /// A `\end`, until it is matched with its `\begin`.
    End {
        name: &'a str,
    },
    /// Label of a vertical arrow in a `CD` environment.
    CdLabel {
        side: Side,
        label: &'a ParseNode<'a>,
    },
    /// A vertical arrow with its labels, in a `CD` environment.
    CdVertArrow(&'a ParseNode<'a>),
    MathClass {
        body: Nodes<'a>,
        class: MathClass,
    },
    MathChoice(&'a MathChoice<'a>),
    XArrow {
        label: &'a str,
        body: Option<&'a ParseNode<'a>>,
        below: Option<&'a ParseNode<'a>>,
    },
    HorizBrace {
        label: &'a str,
        base: &'a ParseNode<'a>,
        is_over: bool,
    },
    Enclose {
        body: &'a ParseNode<'a>,
        kind: &'a Enclosure<'a>,
    },
    Overline(&'a ParseNode<'a>),
    Underline(&'a ParseNode<'a>),
    HBox(Nodes<'a>),
    VCenter(&'a ParseNode<'a>),
    ReflectBox(&'a ParseNode<'a>),
    RaiseBox {
        body: &'a ParseNode<'a>,
        dy: Measurement,
    },
    Lap {
        body: &'a ParseNode<'a>,
        alignment: Lap,
    },
    Smash {
        body: &'a ParseNode<'a>,
        height: bool,
        depth: bool,
    },
    Phantom(Nodes<'a>),
    VPhantom(&'a ParseNode<'a>),
    /// `\pmb`, a bold font faked with a shadow.
    PoorMansBold {
        body: Nodes<'a>,
        class: MathClass,
    },
    Kern(Measurement),
    Rule(&'a Rule),
    /// A line break, `\\`.
    LineBreak {
        new_line: bool,
        size: Option<Measurement>,
    },
    Href {
        href: &'a str,
        body: Nodes<'a>,
    },
    Html {
        /// Names are unique.
        attributes: &'a [(&'a str, &'a str)],
        body: Nodes<'a>,
    },
    /// The HTML part of `\html@mathml`.
    HtmlMathml(Nodes<'a>),
    IncludeGraphics(&'a IncludeGraphics<'a>),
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

impl Op<'_> {
    /// Whether the operator is drawn with an oval over integrals.
    pub fn has_oval(&self) -> bool {
        matches!(self.content, OpContent::Symbol("\\oiint" | "\\oiiint"))
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathClass {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Inner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathFont {
    Rm,
    It,
    Bf,
    Normal,
    SfIt,
    Bb,
    Cal,
    Frak,
    Scr,
    Sf,
    Tt,
    BoldSymbol,
}

/// Commands that change the font of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFont {
    /// `\text`, which resets the shape.
    Text,
    Rm,
    Sf,
    Tt,
    Bf,
    Md,
    It,
    Up,
    Emph,
}

/// A fraction, or something built like one such as a binomial.
#[derive(Clone, Copy, Debug)]
pub struct GenFrac<'a> {
    pub numer: ParseNode<'a>,
    pub denom: ParseNode<'a>,
    /// From `\cfrac`.
    pub continued: bool,
    pub has_bar_line: bool,
    /// `None` for the default thickness.
    pub bar_size: Option<Measurement>,
    pub left_delim: Option<&'a str>,
    pub right_delim: Option<&'a str>,
}

#[derive(Clone, Copy, Debug)]
pub struct LeftRight<'a> {
    pub body: Nodes<'a>,
    pub left: &'a str,
    pub right: &'a str,
    /// Set by a `\color` in the body.
    pub right_color: Option<&'a str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Array<'a> {
    pub rows: &'a [Nodes<'a>],
    /// `None` if the environment says nothing about them.
    pub columns: Option<&'a [Column]>,
    pub separation: Option<ColSeparation>,
    /// Extra space after each row but the last one.
    pub row_gaps: &'a [Option<Measurement>],
    /// Horizontal lines before each row and after the last one.
    /// Each one is true if the line is dashed.
    pub lines_before_row: &'a [&'a [bool]],
    /// `None` if rows cannot have tags.
    /// There may be one more than rows, if the last row was empty.
    pub tags: Option<&'a [RowTag<'a>]>,
    /// Factor on the height of rows.
    pub stretch: f64,
    /// Whether to add a space on both sides.
    pub outer_space: bool,
    pub add_jot: bool,
}

impl Array<'_> {
    pub fn num_columns(&self) -> usize {
        self.rows.iter().map(|row| row.len()).max().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    Separator {
        is_dashed: bool,
    },
    Align {
        /// `l`, `c` or `r`.
        align: char,
        /// Space before and after, in ems, or `None` for the default.
        pregap: Option<f64>,
        postgap: Option<f64>,
    },
}

impl Column {
    pub const fn aligned(align: char) -> Self {
        Column::Align {
            align,
            pregap: None,
            postgap: None,
        }
    }

    pub const fn spaced(align: char, pregap: f64, postgap: f64) -> Self {
        Column::Align {
            align,
            pregap: Some(pregap),
            postgap: Some(postgap),
        }
    }
}

/// Kind of space between columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColSeparation {
    Align,
    AlignAt,
    Gather,
    Small,
    Cd,
}

#[derive(Clone, Copy, Debug)]
pub enum RowTag<'a> {
    None,
    /// The number of the equation.
    Auto,
    Manual(Nodes<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What to show in each style.
#[derive(Clone, Copy, Debug)]
pub struct MathChoice<'a> {
    pub display: Nodes<'a>,
    pub text: Nodes<'a>,
    pub script: Nodes<'a>,
    pub script_script: Nodes<'a>,
}

/// What to draw around or over a node.
#[derive(Clone, Copy, Debug)]
pub enum Enclosure<'a> {
    ColorBox {
        background: &'a str,
    },
    FColorBox {
        border: &'a str,
        background: &'a str,
    },
    FBox,
    Cancel,
    BCancel,
    XCancel,
    Phase,
    Sout,
    Angl,
}

/// Side on which `\llap` and similar commands let their content stick out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lap {
    Left,
    Right,
    Center,
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub shift: Option<Measurement>,
    pub width: Measurement,
    pub height: Measurement,
}

#[derive(Clone, Copy, Debug)]
pub struct IncludeGraphics<'a> {
    pub src: &'a str,
    pub alt: &'a str,
    pub width: Measurement,
    pub height: Measurement,
    pub total_height: Measurement,
}

impl<'a> ParseNode<'a> {
    pub fn loc(&self) -> Option<SourceLocation<'a>> {
        match self {
            ParseNode::Symbol(symbol) => symbol.loc.copied(),
            ParseNode::OrdGroup(group) => group.loc.copied(),
            ParseNode::Accent(accent) => accent.loc.copied(),
            _ => None,
        }
    }

    /// The content of a group with a single node, or else the node itself.
    pub fn unwrap_single(self) -> Self {
        match self {
            ParseNode::OrdGroup(OrdGroup { body: [node], .. }) => *node,
            _ => self,
        }
    }

    /// Class of the atom that starts the node, if it is a relation or a binary operator.
    pub fn binrel_class(&self) -> MathClass {
        let first = match self {
            ParseNode::OrdGroup(OrdGroup {
                body: [first, ..], ..
            }) => first,
            _ => self,
        };
        match first {
            ParseNode::Symbol(Symbol { group, .. }) => match group {
                Group::Bin => MathClass::Bin,
                Group::Rel => MathClass::Rel,
                _ => MathClass::Ord,
            },
            _ => MathClass::Ord,
        }
    }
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

impl ParseNode<'_> {
    /// Whether the node is a single character, maybe in braces or with a font or a color.
    pub fn is_character_box(&self) -> bool {
        match self {
            ParseNode::Symbol(symbol) => !matches!(
                symbol.group,
                Group::Spacing | Group::AccentToken | Group::OpToken
            ),
            ParseNode::OrdGroup(OrdGroup { body: [node], .. })
            | ParseNode::Color { body: [node], .. } => node.is_character_box(),
            ParseNode::Font { body, .. } => body.is_character_box(),
            _ => false,
        }
    }

    /// KaTeX's name for the type of the node, for error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            ParseNode::Symbol(symbol) => match symbol.group {
                Group::AccentToken => "accent-token",
                Group::Mathord => "mathord",
                Group::OpToken => "op-token",
                Group::Spacing => "spacing",
                Group::Textord => "textord",
                _ => "atom",
            },
            ParseNode::OrdGroup(_) => "ordgroup",
            ParseNode::SupSub { .. } => "supsub",
            ParseNode::Accent(_) => "accent",
            ParseNode::AccentUnder { .. } => "accentUnder",
            ParseNode::Op(_) => "op",
            ParseNode::OperatorName { .. } => "operatorname",
            ParseNode::Infix(_) => "infix",
            ParseNode::Internal => "internal",
            ParseNode::Text { .. } => "text",
            ParseNode::Font { .. } => "font",
            ParseNode::Color { .. } => "color",
            ParseNode::Styling { .. } => "styling",
            ParseNode::Sizing { .. } => "sizing",
            ParseNode::GenFrac(_) => "genfrac",
            ParseNode::Sqrt { .. } => "sqrt",
            ParseNode::DelimSizing { .. } => "delimsizing",
            ParseNode::LeftRight(_) => "leftright",
            ParseNode::Right { .. } => "leftright-right",
            ParseNode::Middle { .. } => "middle",
            ParseNode::Array(_) => "array",
            ParseNode::End { .. } => "environment",
            ParseNode::CdLabel { .. } => "cdlabel",
            ParseNode::CdVertArrow(_) => "cdlabelparent",
            ParseNode::MathClass { .. } => "mclass",
            ParseNode::MathChoice(_) => "mathchoice",
            ParseNode::XArrow { .. } => "xArrow",
            ParseNode::HorizBrace { .. } => "horizBrace",
            ParseNode::Enclose { .. } => "enclose",
            ParseNode::Overline(_) => "overline",
            ParseNode::Underline(_) => "underline",
            ParseNode::HBox(_) => "hbox",
            ParseNode::VCenter(_) => "vcenter",
            ParseNode::ReflectBox(_) => "reflectbox",
            ParseNode::RaiseBox { .. } => "raisebox",
            ParseNode::Lap { .. } => "lap",
            ParseNode::Smash { .. } => "smash",
            ParseNode::Phantom(_) => "phantom",
            ParseNode::VPhantom(_) => "vphantom",
            ParseNode::PoorMansBold { .. } => "pmb",
            ParseNode::Kern(_) => "kern",
            ParseNode::Rule(_) => "rule",
            ParseNode::LineBreak { .. } => "cr",
            ParseNode::Href { .. } => "href",
            ParseNode::Html { .. } => "html",
            ParseNode::HtmlMathml(_) => "htmlmathml",
            ParseNode::IncludeGraphics(_) => "includegraphics",
            ParseNode::Verb { .. } => "verb",
            ParseNode::Tag { .. } => "tag",
            ParseNode::ColorToken(_) => "color-token",
            ParseNode::Raw(_) => "raw",
            ParseNode::Url(_) => "url",
            ParseNode::Size { .. } => "size",
        }
    }
}
