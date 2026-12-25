/// A range of an input string, for error messages.
#[derive(Clone, Copy, Debug)]
pub struct SourceLocation<'a> {
    pub input: &'a str,
    /// Tells apart lexers whose inputs may be equal.
    pub lexer_id: u32,
    /// Byte offsets into `input`.
    pub start: usize,
    pub end: usize,
}

impl<'a> SourceLocation<'a> {
    /// From the start of `first` to the end of `last`, if both come from the same lexer.
    pub fn range(first: Option<Self>, last: Option<Self>) -> Option<Self> {
        let (first, last) = (first?, last?);
        (first.lexer_id == last.lexer_id).then_some(SourceLocation {
            end: last.end,
            ..first
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub text: &'a str,
    pub loc: Option<SourceLocation<'a>>,
    /// Do not expand this token.
    pub noexpand: bool,
    /// Used by `\noexpand`.
    pub treat_as_relax: bool,
}

impl<'a> Token<'a> {
    pub const EOF: &'static str = "EOF";

    pub fn new(text: &'a str, loc: Option<SourceLocation<'a>>) -> Self {
        Token {
            text,
            loc,
            noexpand: false,
            treat_as_relax: false,
        }
    }

    pub fn is_eof(&self) -> bool {
        self.text == Self::EOF
    }
}
