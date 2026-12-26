//! What functions do once their arguments are parsed.
//! Port of the handlers in KaTeX's `functions/*.ts`.

use super::{GroupName, Parser};
use crate::{
    data::{Group, Mode},
    error::ParseError,
    gullet::Macro,
    options::Strict,
    parse_node::{
        Accent, Enclosure, GenFrac, Infix, Lap, LeftRight, MathChoice, MathClass, MathFont, Nodes,
        Op, OpContent, ParseNode, Rule, Style, Symbol, TextFont,
    },
    token::Token,
    units::{Measurement, Unit},
};

/// How a function was called.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    pub name: &'a str,
    /// `None` for the replacement of an infix operator.
    pub token: Option<Token<'a>>,
    /// Token at which the enclosing expression ends.
    pub break_on: Option<&'static str>,
}

/// A function that parses what follows its arguments.
#[derive(Clone, Copy, Debug)]
enum ScopedFunction {
    Left,
    Font(MathFont),
    Style(Style),
    Sizing(u8),
    Color,
    Math { close: &'static str },
}

impl ScopedFunction {
    fn find(name: &str) -> Option<Self> {
        Some(match name {
            "\\left" => ScopedFunction::Left,
            "\\rm" => ScopedFunction::Font(MathFont::Rm),
            "\\sf" => ScopedFunction::Font(MathFont::Sf),
            "\\tt" => ScopedFunction::Font(MathFont::Tt),
            "\\bf" => ScopedFunction::Font(MathFont::Bf),
            "\\it" => ScopedFunction::Font(MathFont::It),
            "\\cal" => ScopedFunction::Font(MathFont::Cal),
            "\\displaystyle" => ScopedFunction::Style(Style::Display),
            "\\textstyle" => ScopedFunction::Style(Style::Text),
            "\\scriptstyle" => ScopedFunction::Style(Style::Script),
            "\\scriptscriptstyle" => ScopedFunction::Style(Style::ScriptScript),
            "\\tiny" => ScopedFunction::Sizing(1),
            "\\sixptsize" => ScopedFunction::Sizing(2),
            "\\scriptsize" => ScopedFunction::Sizing(3),
            "\\footnotesize" => ScopedFunction::Sizing(4),
            "\\small" => ScopedFunction::Sizing(5),
            "\\normalsize" => ScopedFunction::Sizing(6),
            "\\large" => ScopedFunction::Sizing(7),
            "\\Large" => ScopedFunction::Sizing(8),
            "\\LARGE" => ScopedFunction::Sizing(9),
            "\\huge" => ScopedFunction::Sizing(10),
            "\\Huge" => ScopedFunction::Sizing(11),
            "\\color" => ScopedFunction::Color,
            "\\(" => ScopedFunction::Math { close: "\\)" },
            "$" => ScopedFunction::Math { close: "$" },
            _ => return None,
        })
    }
}

/// Symbols allowed after `\left`, `\big` and similar commands.
const DELIMITERS: &[&str] = &[
    "(",
    "\\lparen",
    ")",
    "\\rparen",
    "[",
    "\\lbrack",
    "]",
    "\\rbrack",
    "\\{",
    "\\lbrace",
    "\\}",
    "\\rbrace",
    "\\lfloor",
    "\\rfloor",
    "\u{230a}",
    "\u{230b}",
    "\\lceil",
    "\\rceil",
    "\u{2308}",
    "\u{2309}",
    "<",
    ">",
    "\\langle",
    "\u{27e8}",
    "\\rangle",
    "\u{27e9}",
    "\\lt",
    "\\gt",
    "\\lvert",
    "\\rvert",
    "\\lVert",
    "\\rVert",
    "\\lgroup",
    "\\rgroup",
    "\u{27ee}",
    "\u{27ef}",
    "\\lmoustache",
    "\\rmoustache",
    "\u{23b0}",
    "\u{23b1}",
    "/",
    "\\backslash",
    "|",
    "\\vert",
    "\\|",
    "\\Vert",
    "\\uparrow",
    "\\Uparrow",
    "\\downarrow",
    "\\Downarrow",
    "\\updownarrow",
    "\\Updownarrow",
    ".",
];

impl<'a> Parser<'a> {
    pub(super) fn call_function(
        &mut self,
        call: Call<'a>,
        args: &[ParseNode<'a>],
        opt_args: &[Option<ParseNode<'a>>],
    ) -> Result<ParseNode<'a>, ParseError> {
        match self.call_scoped_function(call, args)? {
            Some(node) => Ok(node),
            None => self.call_plain_function(call, args, opt_args),
        }
    }

    #[inline(never)]
    fn call_plain_function(
        &mut self,
        call: Call<'a>,
        args: &[ParseNode<'a>],
        opt_args: &[Option<ParseNode<'a>>],
    ) -> Result<ParseNode<'a>, ParseError> {
        let name = call.name;
        let opt_arg = opt_args.first().copied().flatten();
        Ok(match name {
            "\\relax" => ParseNode::Internal,

            // Accents
            "\\acute" | "\\grave" | "\\ddot" | "\\tilde" | "\\bar" | "\\breve" | "\\check"
            | "\\hat" | "\\vec" | "\\dot" | "\\mathring" => {
                self.accent(name, args[0].unwrap_single(), false, true)
            }
            "\\widecheck" | "\\widehat" | "\\widetilde" => {
                self.accent(name, args[0].unwrap_single(), true, true)
            }
            "\\overrightarrow"
            | "\\overleftarrow"
            | "\\Overrightarrow"
            | "\\overleftrightarrow"
            | "\\overgroup"
            | "\\overlinesegment"
            | "\\overleftharpoon"
            | "\\overrightharpoon" => self.accent(name, args[0].unwrap_single(), true, false),
            "\\'" | "\\`" | "\\^" | "\\~" | "\\=" | "\\u" | "\\." | "\\\"" | "\\c" | "\\r"
            | "\\H" | "\\v" | "\\textcircled" => self.text_accent(name, args[0])?,
            "\\underleftarrow"
            | "\\underrightarrow"
            | "\\underleftrightarrow"
            | "\\undergroup"
            | "\\underlinesegment"
            | "\\utilde" => ParseNode::AccentUnder {
                label: name,
                base: self.alloc(args[0]),
            },
            "\\overbrace" | "\\overbracket" | "\\underbrace" | "\\underbracket" => {
                ParseNode::HorizBrace {
                    label: name,
                    base: self.alloc(args[0]),
                    is_over: name.starts_with("\\over"),
                }
            }

            // Fractions and roots
            "\\frac" | "\\dfrac" | "\\tfrac" | "\\cfrac" | "\\binom" | "\\dbinom" | "\\tbinom"
            | "\\\\atopfrac" | "\\\\bracefrac" | "\\\\brackfrac" => {
                self.fraction(name, args[0], args[1])
            }
            "\\genfrac" => self.general_fraction(args)?,
            "\\over" => self.infix(call, "\\frac", None),
            "\\choose" => self.infix(call, "\\binom", None),
            "\\atop" => self.infix(call, "\\\\atopfrac", None),
            "\\brace" => self.infix(call, "\\\\bracefrac", None),
            "\\brack" => self.infix(call, "\\\\brackfrac", None),
            "\\above" => self.infix(call, "\\\\abovefrac", Some(size_of_node(args[0]))),
            "\\\\abovefrac" => {
                let ParseNode::Infix(Infix { size, .. }) = args[1] else {
                    unreachable!("called with the infix node");
                };
                self.alloc_fraction(GenFrac {
                    numer: args[0],
                    denom: args[2],
                    continued: false,
                    has_bar_line: size.is_some_and(|size| size.number > 0.0),
                    bar_size: *size,
                    left_delim: None,
                    right_delim: None,
                })
            }
            "\\sqrt" => ParseNode::Sqrt {
                body: self.alloc(args[0]),
                index: opt_arg.map(|index| self.alloc(index)),
            },

            // Delimiters
            "\\bigl" => self.sized_delimiter(name, args[0], 1, MathClass::Open)?,
            "\\Bigl" => self.sized_delimiter(name, args[0], 2, MathClass::Open)?,
            "\\biggl" => self.sized_delimiter(name, args[0], 3, MathClass::Open)?,
            "\\Biggl" => self.sized_delimiter(name, args[0], 4, MathClass::Open)?,
            "\\bigr" => self.sized_delimiter(name, args[0], 1, MathClass::Close)?,
            "\\Bigr" => self.sized_delimiter(name, args[0], 2, MathClass::Close)?,
            "\\biggr" => self.sized_delimiter(name, args[0], 3, MathClass::Close)?,
            "\\Biggr" => self.sized_delimiter(name, args[0], 4, MathClass::Close)?,
            "\\bigm" => self.sized_delimiter(name, args[0], 1, MathClass::Rel)?,
            "\\Bigm" => self.sized_delimiter(name, args[0], 2, MathClass::Rel)?,
            "\\biggm" => self.sized_delimiter(name, args[0], 3, MathClass::Rel)?,
            "\\Biggm" => self.sized_delimiter(name, args[0], 4, MathClass::Rel)?,
            "\\big" => self.sized_delimiter(name, args[0], 1, MathClass::Ord)?,
            "\\Big" => self.sized_delimiter(name, args[0], 2, MathClass::Ord)?,
            "\\bigg" => self.sized_delimiter(name, args[0], 3, MathClass::Ord)?,
            "\\Bigg" => self.sized_delimiter(name, args[0], 4, MathClass::Ord)?,
            "\\right" => {
                let color = match self.gullet.macros.get("\\current@color") {
                    None => None,
                    Some(Macro::Text(color)) => Some(color),
                    Some(_) => {
                        return Err(ParseError::new(
                            "\\current@color set to non-string in \\right",
                        ));
                    }
                };
                let delim = check_delimiter(name, args[0])?.text;
                ParseNode::Right { delim, color }
            }
            "\\middle" => {
                let delim = check_delimiter(name, args[0])?;
                if self.left_depth == 0 {
                    return Err(ParseError::at(
                        "\\middle without preceding \\left",
                        delim.loc.copied(),
                    ));
                }
                ParseNode::Middle { delim: delim.text }
            }

            // Operators
            "\\coprod" | "\\bigvee" | "\\bigwedge" | "\\biguplus" | "\\bigcap" | "\\bigcup"
            | "\\intop" | "\\prod" | "\\sum" | "\\bigotimes" | "\\bigoplus" | "\\bigodot"
            | "\\bigsqcup" | "\\smallint" => self.op(OpContent::Symbol(name), true),
            "\u{220f}" => self.op(OpContent::Symbol("\\prod"), true),
            "\u{2210}" => self.op(OpContent::Symbol("\\coprod"), true),
            "\u{2211}" => self.op(OpContent::Symbol("\\sum"), true),
            "\u{22c0}" => self.op(OpContent::Symbol("\\bigwedge"), true),
            "\u{22c1}" => self.op(OpContent::Symbol("\\bigvee"), true),
            "\u{22c2}" => self.op(OpContent::Symbol("\\bigcap"), true),
            "\u{22c3}" => self.op(OpContent::Symbol("\\bigcup"), true),
            "\u{2a00}" => self.op(OpContent::Symbol("\\bigodot"), true),
            "\u{2a01}" => self.op(OpContent::Symbol("\\bigoplus"), true),
            "\u{2a02}" => self.op(OpContent::Symbol("\\bigotimes"), true),
            "\u{2a04}" => self.op(OpContent::Symbol("\\biguplus"), true),
            "\u{2a06}" => self.op(OpContent::Symbol("\\bigsqcup"), true),
            "\\int" | "\\iint" | "\\iiint" | "\\oint" | "\\oiint" | "\\oiiint" => {
                self.op(OpContent::Symbol(name), false)
            }
            "\u{222b}" => self.op(OpContent::Symbol("\\int"), false),
            "\u{222c}" => self.op(OpContent::Symbol("\\iint"), false),
            "\u{222d}" => self.op(OpContent::Symbol("\\iiint"), false),
            "\u{222e}" => self.op(OpContent::Symbol("\\oint"), false),
            "\u{222f}" => self.op(OpContent::Symbol("\\oiint"), false),
            "\u{2230}" => self.op(OpContent::Symbol("\\oiiint"), false),
            "\\arcsin" | "\\arccos" | "\\arctan" | "\\arctg" | "\\arcctg" | "\\arg" | "\\ch"
            | "\\cos" | "\\cosec" | "\\cosh" | "\\cot" | "\\cotg" | "\\coth" | "\\csc"
            | "\\ctg" | "\\cth" | "\\deg" | "\\dim" | "\\exp" | "\\hom" | "\\ker" | "\\lg"
            | "\\ln" | "\\log" | "\\sec" | "\\sin" | "\\sinh" | "\\sh" | "\\tan" | "\\tanh"
            | "\\tg" | "\\th" => self.op(OpContent::Name(name), false),
            "\\det" | "\\gcd" | "\\inf" | "\\lim" | "\\max" | "\\min" | "\\Pr" | "\\sup" => {
                self.op(OpContent::Name(name), true)
            }
            "\\mathop" => self.op(OpContent::Body(self.nodes_of(args[0])), false),
            "\\operatorname@" | "\\operatornamewithlimits" => ParseNode::OperatorName {
                body: self.nodes_of(args[0]),
                limits: false,
                always_handle_sup_sub: name == "\\operatornamewithlimits",
            },

            // Classes
            "\\mathord" => self.math_class(MathClass::Ord, args[0]),
            "\\mathbin" => self.math_class(MathClass::Bin, args[0]),
            "\\mathrel" => self.math_class(MathClass::Rel, args[0]),
            "\\mathopen" => self.math_class(MathClass::Open, args[0]),
            "\\mathclose" => self.math_class(MathClass::Close, args[0]),
            "\\mathpunct" => self.math_class(MathClass::Punct, args[0]),
            "\\mathinner" => self.math_class(MathClass::Inner, args[0]),
            "\\@binrel" => self.math_class(args[0].binrel_class(), args[1]),
            "\\stackrel" | "\\overset" | "\\underset" => self.stack(name, args[0], args[1]),

            // Fonts
            "\\mathrm" => self.font(MathFont::Rm, args[0]),
            "\\mathit" => self.font(MathFont::It, args[0]),
            "\\mathbf" | "\\bold" => self.font(MathFont::Bf, args[0]),
            "\\mathnormal" => self.font(MathFont::Normal, args[0]),
            "\\mathsfit" => self.font(MathFont::SfIt, args[0]),
            "\\mathbb" | "\\Bbb" => self.font(MathFont::Bb, args[0]),
            "\\mathcal" => self.font(MathFont::Cal, args[0]),
            "\\mathfrak" | "\\frak" => self.font(MathFont::Frak, args[0]),
            "\\mathscr" => self.font(MathFont::Scr, args[0]),
            "\\mathsf" => self.font(MathFont::Sf, args[0]),
            "\\mathtt" => self.font(MathFont::Tt, args[0]),
            "\\boldsymbol" | "\\bm" => {
                let node = ParseNode::Font {
                    body: self.alloc(args[0]),
                    font: MathFont::BoldSymbol,
                };
                self.math_class(args[0].binrel_class(), node)
            }
            "\\text" => self.text(TextFont::Text, args[0]),
            "\\textrm" | "\\textnormal" => self.text(TextFont::Rm, args[0]),
            "\\textsf" => self.text(TextFont::Sf, args[0]),
            "\\texttt" => self.text(TextFont::Tt, args[0]),
            "\\textbf" => self.text(TextFont::Bf, args[0]),
            "\\textmd" => self.text(TextFont::Md, args[0]),
            "\\textit" => self.text(TextFont::It, args[0]),
            "\\textup" => self.text(TextFont::Up, args[0]),
            "\\emph" => self.text(TextFont::Emph, args[0]),
            "\\pmb" => ParseNode::PoorMansBold {
                body: self.nodes_of(args[0]),
                class: args[0].binrel_class(),
            },

            // Styles and colors
            "\\mathchoice" => ParseNode::MathChoice(self.arena.alloc(MathChoice {
                display: self.nodes_of(args[0]),
                text: self.nodes_of(args[1]),
                script: self.nodes_of(args[2]),
                script_script: self.nodes_of(args[3]),
            })),
            "\\textcolor" => ParseNode::Color {
                color: string_of_node(args[0]),
                body: self.nodes_of(args[1]),
            },
            "\\)" | "\\]" => return Err(ParseError::new(format!("Mismatched {name}"))),

            // Boxes and lines
            "\\colorbox" => {
                let background = string_of_node(args[0]);
                self.enclose(Enclosure::ColorBox { background }, args[1])
            }
            "\\fcolorbox" => {
                let kind = Enclosure::FColorBox {
                    border: string_of_node(args[0]),
                    background: string_of_node(args[1]),
                };
                self.enclose(kind, args[2])
            }
            "\\fbox" => self.enclose(Enclosure::FBox, args[0]),
            "\\cancel" => self.enclose(Enclosure::Cancel, args[0]),
            "\\bcancel" => self.enclose(Enclosure::BCancel, args[0]),
            "\\xcancel" => self.enclose(Enclosure::XCancel, args[0]),
            "\\phase" => self.enclose(Enclosure::Phase, args[0]),
            "\\angl" => self.enclose(Enclosure::Angl, args[0]),
            "\\sout" => {
                if self.gullet.mode == Mode::Math {
                    self.options.strict.report(
                        "mathVsSout",
                        "LaTeX's \\sout works only in text mode",
                        None,
                    )?;
                }
                self.enclose(Enclosure::Sout, args[0])
            }
            "\\overline" => ParseNode::Overline(self.alloc(args[0])),
            "\\underline" => ParseNode::Underline(self.alloc(args[0])),
            "\\hbox" => ParseNode::HBox(self.nodes_of(args[0])),
            "\\vcenter" => ParseNode::VCenter(self.alloc(args[0])),
            "\\reflectbox" | "\\mathreflectbox" => ParseNode::ReflectBox(self.alloc(args[0])),
            "\\raisebox" => ParseNode::RaiseBox {
                body: self.alloc(args[1]),
                dy: size_of_node(args[0]),
            },
            "\\mathllap" => self.lap(Lap::Left, args[0]),
            "\\mathrlap" => self.lap(Lap::Right, args[0]),
            "\\mathclap" => self.lap(Lap::Center, args[0]),
            "\\smash" => self.smash(opt_arg, args[0])?,
            "\\phantom" => ParseNode::Phantom(self.nodes_of(args[0])),
            "\\vphantom" => ParseNode::VPhantom(self.alloc(args[0])),
            "\\rule" => ParseNode::Rule(self.arena.alloc(Rule {
                shift: opt_arg.map(size_of_node),
                width: size_of_node(args[0]),
                height: size_of_node(args[1]),
            })),
            "\\kern" | "\\mkern" | "\\hskip" | "\\mskip" => self.kern(name, args[0])?,
            "\\\\" => self.line_break()?,

            // Arrows
            "\\xleftarrow"
            | "\\xrightarrow"
            | "\\xLeftarrow"
            | "\\xRightarrow"
            | "\\xleftrightarrow"
            | "\\xLeftrightarrow"
            | "\\xhookleftarrow"
            | "\\xhookrightarrow"
            | "\\xmapsto"
            | "\\xrightharpoondown"
            | "\\xrightharpoonup"
            | "\\xleftharpoondown"
            | "\\xleftharpoonup"
            | "\\xrightleftharpoons"
            | "\\xleftrightharpoons"
            | "\\xlongequal"
            | "\\xtwoheadrightarrow"
            | "\\xtwoheadleftarrow"
            | "\\xtofrom"
            | "\\xrightleftarrows"
            | "\\xrightequilibrium"
            | "\\xleftequilibrium"
            | "\\\\cdrightarrow"
            | "\\\\cdleftarrow"
            | "\\\\cdlongequal" => ParseNode::XArrow {
                label: name,
                body: self.alloc(args[0]),
                below: opt_arg.map(|below| self.alloc(below)),
            },

            // HTML
            "\\href" => self.href(string_of_node(args[0]), args[1]),
            "\\url" => self.url(string_of_node(args[0])),
            "\\htmlClass" | "\\htmlId" | "\\htmlStyle" | "\\htmlData" => {
                self.html(name, string_of_node(args[0]), args[1])?
            }
            "\\html@mathml" => ParseNode::HtmlMathml(self.nodes_of(args[0])),
            "\\includegraphics" => {
                self.include_graphics(opt_arg.map(string_of_node), string_of_node(args[0]))?
            }

            "\\@char" => self.character(args[0])?,
            "\\verb" => {
                return Err(ParseError::new(
                    "\\verb ended by end of line instead of matching delimiter",
                ));
            }
            "\\hline" | "\\hdashline" => {
                return Err(ParseError::new(format!(
                    "{name} valid only within array environment"
                )));
            }
            _ if self.gullet.run_assignment(name)? => ParseNode::Internal,
            _ => return Err(ParseError::new(format!("{name} is not implemented"))),
        })
    }

    /// Call a function that parses what follows its arguments, if it is one.
    /// These can be nested, and `call_plain_function` uses too much stack for that.
    fn call_scoped_function(
        &mut self,
        call: Call<'a>,
        args: &[ParseNode<'a>],
    ) -> Result<Option<ParseNode<'a>>, ParseError> {
        let Some(function) = ScopedFunction::find(call.name) else {
            return Ok(None);
        };
        let node = match function {
            ScopedFunction::Left => self.left(call.name, args[0]),
            ScopedFunction::Font(font) => self.old_font(font, call),
            ScopedFunction::Style(style) => self.style(style, call),
            ScopedFunction::Sizing(size) => self.sizing(size, call),
            ScopedFunction::Color => self.color(string_of_node(args[0]), call),
            ScopedFunction::Math { close } => self.inline_math(close),
        };
        node.map(Some)
    }

    fn alloc(&self, node: ParseNode<'a>) -> &'a ParseNode<'a> {
        self.arena.alloc(node)
    }

    /// The content of a group, or else the node by itself.
    pub(super) fn nodes_of(&self, node: ParseNode<'a>) -> Nodes<'a> {
        match node {
            ParseNode::OrdGroup(group) => group.body,
            _ => self.arena.alloc_slice_copy(&[node]),
        }
    }

    fn accent(
        &self,
        label: &'a str,
        base: ParseNode<'a>,
        is_stretchy: bool,
        is_shifty: bool,
    ) -> ParseNode<'a> {
        ParseNode::Accent(self.arena.alloc(Accent {
            label,
            base,
            loc: None,
            is_stretchy,
            is_shifty,
            mode: self.gullet.mode,
        }))
    }

    fn text_accent(
        &self,
        label: &'a str,
        base: ParseNode<'a>,
    ) -> Result<ParseNode<'a>, ParseError> {
        if self.gullet.mode == Mode::Math {
            self.options.strict.report(
                "mathVsTextAccents",
                &format!("LaTeX's accent {label} works only in text mode"),
                None,
            )?;
        }
        Ok(ParseNode::Accent(self.arena.alloc(Accent {
            label,
            base,
            loc: None,
            is_stretchy: false,
            is_shifty: true,
            mode: Mode::Text,
        })))
    }

    fn alloc_fraction(&self, fraction: GenFrac<'a>) -> ParseNode<'a> {
        ParseNode::GenFrac(self.arena.alloc(fraction))
    }

    fn fraction(&self, name: &str, numer: ParseNode<'a>, denom: ParseNode<'a>) -> ParseNode<'a> {
        let (left_delim, right_delim) = match name {
            "\\binom" | "\\dbinom" | "\\tbinom" => (Some("("), Some(")")),
            "\\\\bracefrac" => (Some("\\{"), Some("\\}")),
            "\\\\brackfrac" => (Some("["), Some("]")),
            _ => (None, None),
        };
        let fraction = self.alloc_fraction(GenFrac {
            numer,
            denom,
            continued: name == "\\cfrac",
            has_bar_line: matches!(name, "\\frac" | "\\dfrac" | "\\tfrac" | "\\cfrac"),
            bar_size: None,
            left_delim,
            right_delim,
        });
        match name {
            "\\cfrac" | "\\dfrac" | "\\dbinom" => self.with_style(Style::Display, fraction),
            "\\tfrac" | "\\tbinom" => self.with_style(Style::Text, fraction),
            _ => fraction,
        }
    }

    fn with_style(&self, style: Style, node: ParseNode<'a>) -> ParseNode<'a> {
        ParseNode::Styling {
            body: self.arena.alloc_slice_copy(&[node]),
            style,
            reset_font: false,
        }
    }

    fn general_fraction(&self, args: &[ParseNode<'a>]) -> Result<ParseNode<'a>, ParseError> {
        let delim = |arg: ParseNode<'a>, expected| match arg.unwrap_single() {
            ParseNode::Symbol(Symbol { group, text, .. }) if group == expected => Some(text),
            _ => None,
        };
        let ParseNode::Size { value, is_blank } = args[2] else {
            unreachable!("parsed as a size");
        };
        let bar_size = (!is_blank).then_some(value);
        let fraction = self.alloc_fraction(GenFrac {
            numer: args[4],
            denom: args[5],
            continued: false,
            has_bar_line: bar_size.is_none_or(|size| size.number > 0.0),
            bar_size,
            left_delim: delim(args[0], Group::Open),
            right_delim: delim(args[1], Group::Close),
        });
        let style = match self.nodes_of(args[3]).first() {
            None => return Ok(fraction),
            Some(ParseNode::Symbol(Symbol {
                group: Group::Textord,
                text,
                ..
            })) => *text,
            // KaTeX throws an internal error.
            Some(node) => return Err(ParseError::at("Invalid style in \\genfrac", node.loc())),
        };
        Ok(match style {
            "0" => self.with_style(Style::Display, fraction),
            "1" => self.with_style(Style::Text, fraction),
            "2" => self.with_style(Style::Script, fraction),
            "3" => self.with_style(Style::ScriptScript, fraction),
            _ => fraction,
        })
    }

    fn infix(
        &self,
        call: Call<'a>,
        replace_with: &'static str,
        size: Option<Measurement>,
    ) -> ParseNode<'a> {
        ParseNode::Infix(self.arena.alloc(Infix {
            replace_with,
            size,
            loc: call.token.and_then(|token| token.loc),
        }))
    }

    fn sized_delimiter(
        &self,
        name: &str,
        delim: ParseNode<'a>,
        size: u8,
        class: MathClass,
    ) -> Result<ParseNode<'a>, ParseError> {
        let delim = check_delimiter(name, delim.unwrap_single())?.text;
        Ok(ParseNode::DelimSizing { delim, size, class })
    }

    /// Parse the rest of `\left( ... \right)`, after the first delimiter.
    fn left(&mut self, name: &str, delim: ParseNode<'a>) -> Result<ParseNode<'a>, ParseError> {
        let left = check_delimiter(name, delim)?.text;
        self.left_depth += 1;
        let body = self.parse_expression(false, None)?;
        self.left_depth -= 1;
        self.check_next("\\right")?;
        let right = self.parse_function(GroupName::Atom, None)?;
        let Some(ParseNode::Right { delim, color }) = right else {
            unreachable!("\\right is a function");
        };
        Ok(ParseNode::LeftRight(self.arena.alloc(LeftRight {
            body,
            left,
            right: delim,
            right_color: color,
        })))
    }

    fn op(&self, content: OpContent<'a>, limits: bool) -> ParseNode<'a> {
        ParseNode::Op(Op {
            content,
            mode: self.gullet.mode,
            limits,
            always_handle_sup_sub: false,
            suppress_base_shift: false,
        })
    }

    fn math_class(&self, class: MathClass, body: ParseNode<'a>) -> ParseNode<'a> {
        ParseNode::MathClass {
            body: self.nodes_of(body),
            class,
        }
    }

    /// Put a script right above or below a base.
    fn stack(&self, name: &str, script: ParseNode<'a>, base: ParseNode<'a>) -> ParseNode<'a> {
        let is_stackrel = name == "\\stackrel";
        let op = ParseNode::Op(Op {
            content: OpContent::Body(self.nodes_of(base)),
            mode: self.gullet.mode,
            limits: true,
            always_handle_sup_sub: true,
            suppress_base_shift: !is_stackrel,
        });
        let script = Some(self.alloc(script));
        let is_below = name == "\\underset";
        let node = ParseNode::SupSub {
            base: Some(self.alloc(op)),
            sup: script.filter(|_| !is_below),
            sub: script.filter(|_| is_below),
        };
        let class = if is_stackrel {
            MathClass::Rel
        } else {
            base.binrel_class()
        };
        self.math_class(class, node)
    }

    fn font(&self, font: MathFont, body: ParseNode<'a>) -> ParseNode<'a> {
        ParseNode::Font {
            body: self.alloc(body.unwrap_single()),
            font,
        }
    }

    /// A font command that applies up to the end of the group.
    fn old_font(&mut self, font: MathFont, call: Call<'a>) -> Result<ParseNode<'a>, ParseError> {
        let body = self.parse_expression(true, call.break_on)?;
        Ok(ParseNode::Font {
            body: self.alloc(ParseNode::from(body)),
            font,
        })
    }

    fn text(&self, font: TextFont, body: ParseNode<'a>) -> ParseNode<'a> {
        ParseNode::Text {
            body: self.nodes_of(body),
            font: Some(font),
        }
    }

    fn style(&mut self, style: Style, call: Call<'a>) -> Result<ParseNode<'a>, ParseError> {
        Ok(ParseNode::Styling {
            body: self.parse_expression(true, call.break_on)?,
            style,
            reset_font: false,
        })
    }

    fn sizing(&mut self, size: u8, call: Call<'a>) -> Result<ParseNode<'a>, ParseError> {
        let body = self.parse_expression(false, call.break_on)?;
        Ok(ParseNode::Sizing { body, size })
    }

    /// A color that applies up to the end of the group.
    fn color(&mut self, color: &'a str, call: Call<'a>) -> Result<ParseNode<'a>, ParseError> {
        let macros = &mut self.gullet.macros;
        // Read by \right.
        macros.set("\\current@color", Some(Macro::Text(color)));
        let body = self.parse_expression(true, call.break_on)?;
        Ok(ParseNode::Color { color, body })
    }

    /// Parse math inside text, up to `close`.
    fn inline_math(&mut self, close: &'static str) -> Result<ParseNode<'a>, ParseError> {
        let outer_mode = self.gullet.mode;
        self.gullet.mode = Mode::Math;
        let body = self.parse_expression(false, Some(close))?;
        self.expect(close)?;
        self.gullet.mode = outer_mode;
        Ok(ParseNode::Styling {
            body,
            style: Style::Text,
            reset_font: true,
        })
    }

    fn enclose(&self, kind: Enclosure<'a>, body: ParseNode<'a>) -> ParseNode<'a> {
        ParseNode::Enclose {
            body: self.alloc(body),
            kind: self.arena.alloc(kind),
        }
    }

    fn lap(&self, alignment: Lap, body: ParseNode<'a>) -> ParseNode<'a> {
        ParseNode::Lap {
            body: self.alloc(body),
            alignment,
        }
    }

    /// The optional argument tells what to smash: `t` for the height, `b` for the depth.
    fn smash(
        &self,
        parts: Option<ParseNode<'a>>,
        body: ParseNode<'a>,
    ) -> Result<ParseNode<'a>, ParseError> {
        let (mut height, mut depth) = (parts.is_none(), parts.is_none());
        for node in parts.map_or(&[][..], |parts| self.nodes_of(parts)) {
            match node {
                ParseNode::Symbol(Symbol { text: "t", .. }) => height = true,
                ParseNode::Symbol(Symbol { text: "b", .. }) => depth = true,
                ParseNode::Symbol(_) => {
                    (height, depth) = (false, false);
                    break;
                }
                // KaTeX throws an internal error.
                _ => {
                    return Err(ParseError::at(
                        "Invalid optional argument of \\smash",
                        node.loc(),
                    ));
                }
            }
        }
        Ok(ParseNode::Smash {
            body: self.alloc(body),
            height,
            depth,
        })
    }

    fn kern(&self, name: &str, size: ParseNode<'a>) -> Result<ParseNode<'a>, ParseError> {
        let size = size_of_node(size);
        let report = |message: String| {
            let strict = self.options.strict;
            strict.report(
                "mathVsTextUnits",
                &format!("LaTeX's {name} {message}"),
                None,
            )
        };
        if matches!(name, "\\mkern" | "\\mskip") {
            if size.unit != Unit::Mu {
                let unit = size.unit.name();
                report(format!("supports only mu units, not {unit} units"))?;
            }
            if self.gullet.mode != Mode::Math {
                report("works only in math mode".to_owned())?;
            }
        } else if size.unit == Unit::Mu {
            report("doesn't support mu units".to_owned())?;
        }
        Ok(ParseNode::Kern(size))
    }

    fn line_break(&mut self) -> Result<ParseNode<'a>, ParseError> {
        let size = if self.gullet.future()?.text == "[" {
            self.parse_size(true)?
        } else {
            None
        };
        Ok(ParseNode::LineBreak {
            // In LaTeX, it does nothing in display mode.
            new_line: !self.options.display_mode || self.options.strict != Strict::Error,
            size: size.map(size_of_node),
        })
    }

    /// A character given by its code.
    fn character(&self, arg: ParseNode<'a>) -> Result<ParseNode<'a>, ParseError> {
        let mut number = String::new();
        for node in self.nodes_of(arg) {
            match node {
                ParseNode::Symbol(symbol) if symbol.group == Group::Textord => {
                    number.push_str(symbol.text);
                }
                _ => {
                    return Err(ParseError::at(
                        "\\@char has non-numeric argument",
                        arg.loc(),
                    ));
                }
            }
        }
        let Some(code) = parse_int(&number) else {
            return Err(ParseError::new(format!(
                "\\@char has non-numeric argument {number}"
            )));
        };
        let Some(code) = u32::try_from(code).ok().filter(|code| *code <= 0x10ffff) else {
            return Err(ParseError::new(format!(
                "\\@char with invalid code point {number}"
            )));
        };
        // Strings cannot hold surrogates.
        let c = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
        Ok(ParseNode::Symbol(Symbol {
            text: self.arena.alloc_str(c.encode_utf8(&mut [0; 4])),
            loc: None,
            group: Group::Textord,
            mode: self.gullet.mode,
        }))
    }
}

fn check_delimiter<'a>(func: &str, node: ParseNode<'a>) -> Result<Symbol<'a>, ParseError> {
    let error = match node {
        ParseNode::Symbol(symbol) if DELIMITERS.contains(&symbol.text) => return Ok(symbol),
        ParseNode::Symbol(symbol) => format!("Invalid delimiter '{}' after '{func}'", symbol.text),
        _ => format!("Invalid delimiter type '{}'", node.type_name()),
    };
    Err(ParseError::at(error, node.loc()))
}

/// Value of an argument parsed as a size.
fn size_of_node(node: ParseNode) -> Measurement {
    match node {
        ParseNode::Size { value, .. } => value,
        _ => unreachable!("not a size: {node:?}"),
    }
}

/// Value of an argument parsed as a color, a URL or a raw string.
fn string_of_node(node: ParseNode<'_>) -> &str {
    match node {
        ParseNode::ColorToken(s) | ParseNode::Url(s) | ParseNode::Raw(s) => s,
        _ => unreachable!("not a string: {node:?}"),
    }
}

/// Like JavaScript's `parseInt`, for a string without spaces.
/// Large numbers saturate.
fn parse_int(s: &str) -> Option<i64> {
    let (sign, s) = match s.strip_prefix('-') {
        Some(s) => (-1, s),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let (radix, s) = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(s) => (16, s),
        None => (10, s),
    };
    let mut digits = s.chars().map_while(|c| c.to_digit(radix)).peekable();
    digits.peek()?;
    Some(digits.fold(0, |n: i64, digit| {
        let n = n.saturating_mul(radix.into());
        n.saturating_add(sign * i64::from(digit))
    }))
}
