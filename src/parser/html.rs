//! Functions for links, images and raw HTML attributes.

use bumpalo::collections::{String as BumpString, Vec as BumpVec};

use super::{Parser, arguments::find_size};
use crate::{
    error::ParseError,
    parse_node::{IncludeGraphics, ParseNode, Symbol, TextFont},
    units::{Measurement, Unit},
};

impl<'a> Parser<'a> {
    pub(super) fn href(&self, href: &'a str, body: ParseNode<'a>) -> ParseNode<'a> {
        if !self.is_trusted_url(href) {
            return self.unsupported_command("\\href");
        }
        ParseNode::Href {
            href,
            body: self.nodes_of(body),
        }
    }

    pub(super) fn url(&self, href: &'a str) -> ParseNode<'a> {
        if !self.is_trusted_url(href) {
            return self.unsupported_command("\\url");
        }
        let letters = self.text_letters(href).iter().map(|node| match node {
            ParseNode::Symbol(symbol) if symbol.text == "~" => ParseNode::Symbol(Symbol {
                text: "\\textasciitilde",
                ..*symbol
            }),
            _ => *node,
        });
        let text = ParseNode::Text {
            body: BumpVec::from_iter_in(letters, self.arena).into_bump_slice(),
            font: Some(TextFont::Tt),
        };
        ParseNode::Href {
            href,
            body: self.nodes_of(text),
        }
    }

    pub(super) fn html(
        &self,
        name: &'a str,
        value: &'a str,
        body: ParseNode<'a>,
    ) -> Result<ParseNode<'a>, ParseError> {
        self.options.strict.report(
            "htmlExtension",
            "HTML extension is disabled on strict mode",
            None,
        )?;
        let attributes = match name {
            "\\htmlClass" => self.arena.alloc_slice_copy(&[("class", value)]),
            "\\htmlId" => self.arena.alloc_slice_copy(&[("id", value)]),
            "\\htmlStyle" => self.arena.alloc_slice_copy(&[("style", value)]),
            _ => self.parse_html_data(value)?,
        };
        if !self.options.trust {
            return Ok(self.unsupported_command(name));
        }
        Ok(ParseNode::Html {
            attributes,
            body: self.nodes_of(body),
        })
    }

    /// Parse `key=value` pairs separated by commas, where `{,}` is a literal comma.
    fn parse_html_data(&self, data: &'a str) -> Result<&'a [(&'a str, &'a str)], ParseError> {
        let mut attributes: BumpVec<(&str, &str)> = BumpVec::new_in(self.arena);
        let mut item = BumpString::new_in(self.arena);
        let mut rest = data;
        loop {
            if let Some(after) = rest.strip_prefix("{,}") {
                item.push(',');
                rest = after;
                continue;
            }
            let mut chars = rest.chars();
            let c = chars.next();
            rest = chars.as_str();
            if let Some(c) = c.filter(|c| *c != ',') {
                item.push(c);
                continue;
            }

            let pair = std::mem::replace(&mut item, BumpString::new_in(self.arena));
            let pair = pair.into_bump_str();
            let Some((key, value)) = pair.split_once('=') else {
                return Err(ParseError::new(format!(
                    "\\htmlData key/value '{pair}' missing equals sign"
                )));
            };
            let key = bumpalo::format!(in self.arena, "data-{}", trim(key)).into_bump_str();
            match attributes.iter_mut().find(|(other, _)| *other == key) {
                Some(attribute) => attribute.1 = value,
                None => attributes.push((key, value)),
            }
            if c.is_none() {
                return Ok(attributes.into_bump_slice());
            }
        }
    }

    pub(super) fn include_graphics(
        &self,
        attributes: Option<&'a str>,
        src: &'a str,
    ) -> Result<ParseNode<'a>, ParseError> {
        let em = |number| Measurement {
            number,
            unit: Unit::Em,
        };
        let mut image = IncludeGraphics {
            src,
            alt: "",
            width: em(0.0),
            // About the height of a character.
            height: em(0.9),
            total_height: em(0.0),
        };
        for attribute in attributes.unwrap_or_default().split(',') {
            let Some((key, value)) = attribute.split_once('=') else {
                continue;
            };
            if value.contains('=') {
                continue;
            }
            let value = trim(value);
            match trim(key) {
                "alt" => image.alt = value,
                "width" => image.width = parse_image_size(value)?,
                "height" => image.height = parse_image_size(value)?,
                "totalheight" => image.total_height = parse_image_size(value)?,
                _ => {
                    return Err(ParseError::new(format!(
                        "Invalid key: '{key}' in \\includegraphics."
                    )));
                }
            }
        }
        if image.alt.is_empty() {
            // The file name, without its extension.
            let name = src.rsplit(['\\', '/']).next().unwrap_or_default();
            image.alt = name.rsplit_once('.').map_or("", |(stem, _)| stem);
        }
        if !self.is_trusted_url(src) {
            return Ok(self.unsupported_command("\\includegraphics"));
        }
        Ok(ParseNode::IncludeGraphics(self.arena.alloc(image)))
    }

    fn is_trusted_url(&self, url: &str) -> bool {
        self.options.trust && has_valid_protocol(url)
    }
}

/// Like JavaScript's `trim`.
fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}

/// Parse a size, in big points if it has no unit.
fn parse_image_size(s: &str) -> Result<Measurement, ParseError> {
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    let is_number = digits.contains(|c: char| c.is_ascii_digit())
        && digits
            .trim_start_matches(' ')
            .split('.')
            .all(|part| part.bytes().all(|b| b.is_ascii_digit()))
        && digits.matches('.').count() <= 1;
    if is_number {
        return Ok(Measurement {
            // KaTeX also gets NaN if there is a space after the sign.
            number: s.parse().unwrap_or(f64::NAN),
            unit: Unit::Bp,
        });
    }
    let Some((number, unit)) = find_size(s) else {
        return Err(ParseError::new(format!(
            "Invalid size: '{s}' in \\includegraphics"
        )));
    };
    let Some(unit) = Unit::from_name(unit) else {
        return Err(ParseError::new(format!(
            "Invalid unit: '{unit}' in \\includegraphics."
        )));
    };
    Ok(Measurement { number, unit })
}

/// Whether a URL is relative or starts with a well-formed protocol.
/// Rejects colons written as HTML entities.
fn has_valid_protocol(url: &str) -> bool {
    let url = url.trim_start_matches(|c| c <= ' ');
    for (i, c) in url.char_indices() {
        match c {
            ':' => {
                let protocol = &url[..i];
                return protocol.starts_with(|c: char| c.is_ascii_alphabetic())
                    && protocol
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b));
            }
            '&' if is_colon_entity(&url[i..]) => return false,
            '\\' | '/' | '#' | '?' => return true,
            _ => {}
        }
    }
    true
}

/// Whether `s` matches `/^(&#0*58|&#x0*3a|&colon)/i`.
fn is_colon_entity(s: &str) -> bool {
    let starts_with = |s: &str, prefix: &str| {
        s.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    };
    let has_code = |prefix: &str, code| {
        starts_with(s, prefix) && starts_with(s[prefix.len()..].trim_start_matches('0'), code)
    };
    starts_with(s, "&colon") || has_code("&#x", "3a") || has_code("&#", "58")
}
