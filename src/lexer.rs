use crate::{
    error::ParseError,
    options::Strict,
    token::{SourceLocation, Token},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Catcode {
    Active,
    Comment,
    Other,
}

/// Splits its input into tokens, like the regular expression of KaTeX's `Lexer.ts`.
#[derive(Debug)]
pub struct Lexer<'a> {
    input: &'a str,
    id: u32,
    strict: Strict,
    pos: usize,
    /// Catcodes of `%` and `~`, the only characters that have one.
    pub percent: Catcode,
    pub tilde: Catcode,
}

impl<'a> Lexer<'a> {
    /// The id must be unique within a render.
    pub fn new(input: &'a str, id: u32, strict: Strict) -> Self {
        Lexer {
            input,
            id,
            strict,
            pos: 0,
            percent: Catcode::Comment,
            tilde: Catcode::Active,
        }
    }

    pub fn catcode(&self, text: &str) -> Option<Catcode> {
        match text {
            "%" => Some(self.percent),
            "~" => Some(self.tilde),
            _ => None,
        }
    }

    /// Next token, or `EOF` forever at the end.
    pub fn lex(&mut self) -> Result<Token<'a>, ParseError> {
        loop {
            let start = self.pos;
            let rest = &self.input[start..];
            let Some(c) = rest.chars().next() else {
                return Ok(Token::new(Token::EOF, Some(self.loc(start, start))));
            };
            let Some((text, len)) = scan(rest, c) else {
                // Not a surrogate pair, those always match.
                return Err(ParseError::at(
                    format!("Unexpected character: '{c}'"),
                    Some(self.loc(start, start + c.len_utf8())),
                ));
            };
            self.pos += len;
            if text != "%" || self.percent != Catcode::Comment {
                return Ok(Token::new(text, Some(self.loc(start, self.pos))));
            }
            self.skip_comment()?;
        }
    }

    fn skip_comment(&mut self) -> Result<(), ParseError> {
        match self.input[self.pos..].find('\n') {
            Some(i) => self.pos += i + 1,
            None => {
                self.pos = self.input.len();
                self.strict.report(
                    "commentAtEnd",
                    "% comment has no terminating newline; LaTeX would \
                     fail because of commenting the end of math mode (e.g. $)",
                    None,
                )?;
            }
        }
        Ok(())
    }

    fn loc(&self, start: usize, end: usize) -> SourceLocation<'a> {
        SourceLocation {
            input: self.input,
            lexer_id: self.id,
            start,
            end,
        }
    }
}

/// Text of the token at the start of `s`, and how many bytes it takes.
/// `c` is the first character of `s`.
fn scan(s: &str, c: char) -> Option<(&str, usize)> {
    match c {
        ' ' | '\r' | '\n' | '\t' => Some((" ", count(s, is_space))),
        '\\' => scan_command(s),
        '!'..='\u{2027}' | '\u{202a}'..='\u{d7ff}' | '\u{f900}'..='\u{ffff}' | '\u{10000}'.. => {
            let len = c.len_utf8();
            let len = len + count(&s[len..], |c| matches!(c, '\u{300}'..='\u{36f}'));
            Some((&s[..len], len))
        }
        _ => None,
    }
}

/// Scan a token that starts with a backslash.
fn scan_command(s: &str) -> Option<(&str, usize)> {
    let c = s[1..].chars().next()?;
    if is_space(c) {
        // Any spaces, with at most one newline.
        let mut len = 1 + count(&s[1..], is_blank);
        if s[len..].starts_with('\n') {
            len += 1;
            len += count(&s[len..], is_blank);
        }
        return Some(("\\ ", len));
    }
    if let Some(len) = scan_verb(s) {
        return Some((&s[..len], len));
    }
    let word = 1 + count(&s[1..], |c| c.is_ascii_alphabetic() || c == '@');
    if word > 1 {
        return Some((&s[..word], word + count(&s[word..], is_space)));
    }
    // KaTeX rejects a backslash before a surrogate pair.
    let len = 1 + c.len_utf8();
    (c <= '\u{ffff}').then(|| (&s[..len], len))
}

/// Length of `\verb|...|` or `\verb*|...|`, if it is complete and on one line.
fn scan_verb(s: &str) -> Option<usize> {
    let rest = s.strip_prefix("\\verb")?;
    let body = match rest.strip_prefix('*') {
        Some(body) => body,
        None if rest.starts_with(|c: char| c.is_ascii_alphabetic()) => return None,
        None => rest,
    };
    let delim = body.chars().next()?;
    let content = &body[delim.len_utf8()..];
    let end = content.find([delim, '\n', '\r', '\u{2028}', '\u{2029}'])?;
    let after = content[end..].strip_prefix(delim)?;
    Some(s.len() - after.len())
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\r' | '\t')
}

fn is_space(c: char) -> bool {
    is_blank(c) || c == '\n'
}

/// Length in bytes of the longest prefix whose characters all match.
fn count(s: &str, matches: impl Fn(char) -> bool) -> usize {
    s.find(|c| !matches(c)).unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(input: &str, strict: Strict) -> Result<Vec<&str>, String> {
        let mut lexer = Lexer::new(input, 0, strict);
        let mut texts = Vec::new();
        loop {
            let token = lexer.lex().map_err(|e| e.to_string())?;
            if token.is_eof() {
                return Ok(texts);
            }
            texts.push(token.text);
        }
    }

    #[track_caller]
    fn check(input: &str, expected: &[&str]) {
        assert_eq!(lex(input, Strict::Warn).unwrap(), expected);
    }

    #[test]
    fn characters() {
        check("", &[]);
        check("a1 \n\t b", &["a", "1", " ", "b"]);
        check("e\u{301}\u{323}x", &["e\u{301}\u{323}", "x"]);
        check("\u{1d400}\u{301}~", &["\u{1d400}\u{301}", "~"]);
    }

    #[test]
    fn commands() {
        check("\\alpha  \n b\\@x1", &["\\alpha", "b", "\\@x", "1"]);
        check("\\\\\\'e\\{", &["\\\\", "\\'", "e", "\\{"]);
        check("\\ \t\n \n x", &["\\ ", " ", "x"]);
        check("\\\n\nx", &["\\ ", " ", "x"]);
    }

    #[test]
    fn verb() {
        check("\\verb|a b|c", &["\\verb|a b|", "c"]);
        check("\\verb*!%!", &["\\verb*!%!"]);
        check("\\verb||", &["\\verb||"]);
        check("\\verbatim", &["\\verbatim"]);
        check("\\verb|a\n|", &["\\verb", "|", "a", " ", "|"]);
        check("\\verb*|a", &["\\verb", "*", "|", "a"]);
    }

    #[test]
    fn comments() {
        check("a%b\n  c", &["a", " ", "c"]);
        check("a%b\n%c\nd", &["a", "d"]);
        check("a%b", &["a"]);
        check("\\%", &["\\%"]);
        assert_eq!(
            lex("a%b", Strict::Error).unwrap_err(),
            "KaTeX parse error: LaTeX-incompatible input and strict mode is set to 'error': \
             % comment has no terminating newline; LaTeX would fail because of commenting \
             the end of math mode (e.g. $) [commentAtEnd]"
        );
        let mut lexer = Lexer::new("%a", 0, Strict::Warn);
        lexer.percent = Catcode::Other;
        assert_eq!(lexer.lex().unwrap().text, "%");
    }

    #[test]
    fn errors() {
        assert_eq!(
            lex("a\\", Strict::Warn).unwrap_err(),
            "KaTeX parse error: Unexpected character: '\\' at position 2: a\\\u{332}"
        );
        // Positions count UTF-16 code units.
        assert_eq!(
            lex("\u{1d400}\u{1}23456789abcdefghi", Strict::Warn).unwrap_err(),
            "KaTeX parse error: Unexpected character: '\u{1}' at position 3: \
             \u{1d400}\u{1}\u{332}23456789abcdefg\u{2026}"
        );
    }
}
