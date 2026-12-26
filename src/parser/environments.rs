//! Environments that are arrays, from KaTeX's `environments/array.ts`.

use bumpalo::collections::{String as BumpString, Vec as BumpVec};

use super::{GroupName, Parser, functions::size_of_node};
use crate::{
    data::{FunctionSpec, Group},
    error::ParseError,
    gullet::Macro,
    parse_node::{Array, ColSeparation, Column, LeftRight, Nodes, ParseNode, RowTag, Style},
    token::Token,
};

/// How to parse an array.
#[derive(Clone, Copy, Debug)]
struct Layout<'a> {
    style: Style,
    columns: Option<&'a [Column]>,
    separation: Option<ColSeparation>,
    /// Add a space on both sides of the array.
    outer_space: bool,
    add_jot: bool,
    /// `None` to use `\arraystretch`.
    stretch: Option<f64>,
    tags: Tags,
    single_row: bool,
    /// Keep the row of an array that has a single empty cell.
    keep_empty_row: bool,
    max_columns: Option<usize>,
    /// Start every second cell with an empty group, so that operators there are binary.
    pad_even_cells: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tags {
    Forbidden,
    /// Only with `\tag`.
    Manual,
    /// Rows without a `\tag` are numbered.
    Auto,
}

impl Layout<'_> {
    fn new(style: Style) -> Self {
        Layout {
            style,
            columns: None,
            separation: None,
            outer_space: false,
            add_jot: false,
            stretch: None,
            tags: Tags::Forbidden,
            single_row: false,
            keep_empty_row: false,
            max_columns: None,
            pad_even_cells: false,
        }
    }
}

impl<'a> Parser<'a> {
    /// Parse the rest of `\begin{name} ... \end{name}`, after the first name.
    pub(super) fn begin(&mut self, name_group: ParseNode<'a>) -> Result<ParseNode<'a>, ParseError> {
        let name = self.environment_name(name_group)?;
        let node = self.parse_environment(name, name_group)?;
        self.check_next("\\end")?;
        let end = self.fetch()?;
        let Some(ParseNode::End { name: end_name }) = self.parse_function(GroupName::Atom, None)?
        else {
            unreachable!("\\end is a function");
        };
        if end_name != name {
            return Err(ParseError::at(
                format!("Mismatch: \\begin{{{name}}} matched by \\end{{{end_name}}}"),
                end.loc,
            ));
        }
        Ok(node)
    }

    pub(super) fn environment_name(&self, group: ParseNode<'a>) -> Result<&'a str, ParseError> {
        self.plain_text(
            group,
            true,
            "Environment name should contain only text characters and spaces",
        )
    }

    /// Text of a group of plain characters.
    /// Anything else fails with the given message.
    pub(super) fn plain_text(
        &self,
        group: ParseNode<'a>,
        allow_spaces: bool,
        message: &str,
    ) -> Result<&'a str, ParseError> {
        let mut text = BumpString::new_in(self.arena);
        for node in self.nodes_of(group) {
            match node {
                ParseNode::Symbol(symbol)
                    if symbol.group == Group::Textord || (allow_spaces && symbol.text == " ") =>
                {
                    text.push_str(symbol.text);
                }
                _ => return Err(ParseError::at(message, group.loc())),
            }
        }
        Ok(text.into_bump_str())
    }

    fn parse_environment(
        &mut self,
        name: &'a str,
        name_group: ParseNode<'a>,
    ) -> Result<ParseNode<'a>, ParseError> {
        match name {
            "array" | "darray" => self.array(name),
            "matrix" | "matrix*" => self.matrix(name, None),
            "pmatrix" | "pmatrix*" => self.matrix(name, Some(("(", ")"))),
            "bmatrix" | "bmatrix*" => self.matrix(name, Some(("[", "]"))),
            "Bmatrix" | "Bmatrix*" => self.matrix(name, Some(("\\{", "\\}"))),
            "vmatrix" | "vmatrix*" => self.matrix(name, Some(("|", "|"))),
            "Vmatrix" | "Vmatrix*" => self.matrix(name, Some(("\\Vert", "\\Vert"))),
            "smallmatrix" => self.small_matrix(),
            "subarray" => self.subarray(name),
            "cases" => self.cases(Style::Text, "\\{", "."),
            "dcases" => self.cases(Style::Display, "\\{", "."),
            "rcases" => self.cases(Style::Text, ".", "\\}"),
            "drcases" => self.cases(Style::Display, ".", "\\}"),
            "align" => self.aligned(name, Tags::Auto),
            "align*" => self.aligned(name, Tags::Manual),
            "aligned" => self.aligned(name, Tags::Forbidden),
            "split" => self.aligned(name, Tags::Forbidden),
            "alignat" => self.aligned(name, Tags::Auto),
            "alignat*" => self.aligned(name, Tags::Manual),
            "alignedat" => self.aligned(name, Tags::Forbidden),
            "gather" => self.gathered(name, Tags::Auto),
            "gather*" => self.gathered(name, Tags::Manual),
            "gathered" => self.gathered(name, Tags::Forbidden),
            "equation" => self.equation(name, Tags::Auto),
            "equation*" => self.equation(name, Tags::Manual),
            "CD" => {
                self.check_display_mode(name)?;
                self.commutative_diagram()
            }
            _ => Err(ParseError::at(
                format!("No such environment: {name}"),
                name_group.loc(),
            )),
        }
    }

    fn check_display_mode(&self, name: &str) -> Result<(), ParseError> {
        if self.options.display_mode {
            return Ok(());
        }
        Err(ParseError::new(format!(
            "{{{name}}} can be used only in display mode."
        )))
    }

    /// Parse the only argument of an environment.
    fn environment_argument(&mut self, name: &str) -> Result<ParseNode<'a>, ParseError> {
        const SPEC: FunctionSpec = FunctionSpec {
            num_args: 1,
            ..FunctionSpec::DEFAULT
        };
        let func = self.arena.alloc_str(&format!("\\begin{{{name}}}"));
        Ok(self.parse_arguments(func, &SPEC)?.args[0])
    }

    /// Parse the argument that describes the columns, such as `l|c`.
    /// `find` gives the meaning of each symbol.
    fn columns_argument(
        &mut self,
        name: &str,
        find: impl Fn(&str) -> Option<Column>,
    ) -> Result<&'a [Column], ParseError> {
        let arg = self.environment_argument(name)?;
        let mut columns = BumpVec::new_in(self.arena);
        for node in self.nodes_of(arg) {
            let text = match node {
                ParseNode::Symbol(symbol) => symbol.text,
                // KaTeX throws an internal error.
                _ => node.type_name(),
            };
            let column = find(text).ok_or_else(|| {
                ParseError::at(format!("Unknown column alignment: {text}"), node.loc())
            })?;
            columns.push(column);
        }
        Ok(columns.into_bump_slice())
    }

    fn array(&mut self, name: &str) -> Result<ParseNode<'a>, ParseError> {
        let columns = self.columns_argument(name, |text| match text {
            "|" => Some(Column::Separator { is_dashed: false }),
            ":" => Some(Column::Separator { is_dashed: true }),
            _ => find_alignment(text).map(Column::aligned),
        })?;
        let array = self.parse_array(Layout {
            columns: Some(columns),
            outer_space: true,
            max_columns: Some(columns.len()),
            ..Layout::new(if name == "darray" {
                Style::Display
            } else {
                Style::Text
            })
        })?;
        Ok(self.alloc_array(array))
    }

    fn matrix(
        &mut self,
        name: &str,
        delims: Option<(&'static str, &'static str)>,
    ) -> Result<ParseNode<'a>, ParseError> {
        let mut align = 'c';
        if name.ends_with('*') {
            self.consume_spaces()?;
            if self.fetch()?.text == "[" {
                self.consume();
                self.consume_spaces()?;
                let token = self.fetch()?;
                align = find_alignment(token.text)
                    .ok_or_else(|| ParseError::at("Expected l or c or r", token.loc))?;
                self.consume();
                self.consume_spaces()?;
                self.expect("]")?;
            }
        }
        let mut array = self.parse_array(Layout::new(Style::Text))?;
        let columns = std::iter::repeat_n(Column::aligned(align), array.num_columns());
        array.columns = Some(BumpVec::from_iter_in(columns, self.arena).into_bump_slice());
        let node = self.alloc_array(array);
        Ok(match delims {
            Some((left, right)) => self.delimited(left, node, right),
            None => node,
        })
    }

    fn small_matrix(&mut self) -> Result<ParseNode<'a>, ParseError> {
        let array = self.parse_array(Layout {
            stretch: Some(0.5),
            ..Layout::new(Style::Script)
        })?;
        Ok(self.alloc_array(Array {
            separation: Some(ColSeparation::Small),
            ..array
        }))
    }

    fn subarray(&mut self, name: &str) -> Result<ParseNode<'a>, ParseError> {
        let error = || ParseError::new("{subarray} can contain only one column");
        let columns = self.columns_argument(name, |text| {
            let align = find_alignment(text).filter(|align| *align != 'r');
            align.map(Column::aligned)
        })?;
        if columns.len() > 1 {
            return Err(error());
        }
        let array = self.parse_array(Layout {
            columns: Some(columns),
            stretch: Some(0.5),
            ..Layout::new(Style::Script)
        })?;
        if array.rows.first().is_some_and(|row| row.len() > 1) {
            return Err(error());
        }
        Ok(self.alloc_array(array))
    }

    fn cases(
        &mut self,
        style: Style,
        left: &'static str,
        right: &'static str,
    ) -> Result<ParseNode<'a>, ParseError> {
        const COLUMNS: &[Column] = &[Column::spaced('l', 0.0, 1.0), Column::spaced('l', 0.0, 0.0)];
        let array = self.parse_array(Layout {
            columns: Some(COLUMNS),
            stretch: Some(1.2),
            ..Layout::new(style)
        })?;
        let node = self.alloc_array(array);
        Ok(self.delimited(left, node, right))
    }

    /// `align` and its variants.
    fn aligned(&mut self, name: &str, tags: Tags) -> Result<ParseNode<'a>, ParseError> {
        let arg = match name {
            "alignat" | "alignat*" | "alignedat" => Some(self.environment_argument(name)?),
            _ => None,
        };
        if !matches!(name, "aligned" | "alignedat") {
            self.check_display_mode(name)?;
        }
        let separation = match arg {
            Some(_) => ColSeparation::AlignAt,
            None => ColSeparation::Align,
        };
        let array = self.parse_array(Layout {
            separation: Some(separation),
            add_jot: true,
            tags,
            keep_empty_row: true,
            max_columns: (name == "split").then_some(2),
            pad_even_cells: true,
            ..Layout::new(Style::Display)
        })?;
        if let Some(arg) = arg {
            let max = self.pairs_of_columns(arg)?;
            let limit = max.saturating_mul(2);
            if let Some(row) = array.rows.iter().find(|row| row.len() > limit) {
                let pairs = row.len() as f64 / 2.0;
                return Err(ParseError::new(format!(
                    "Too many math in a row: expected {max}, but got {pairs}"
                )));
            }
        }
        // KaTeX also describes the columns announced but not used, which has no effect.
        let columns = (0..array.num_columns()).map(|i| {
            let align = if i % 2 == 0 { 'r' } else { 'l' };
            let is_spaced = arg.is_none() && i > 0 && i % 2 == 0;
            Column::spaced(align, if is_spaced { 1.0 } else { 0.0 }, 0.0)
        });
        let columns = BumpVec::from_iter_in(columns, self.arena).into_bump_slice();
        Ok(self.alloc_array(Array {
            columns: Some(columns),
            ..array
        }))
    }

    /// Value of the argument of `alignat`.
    fn pairs_of_columns(&self, arg: ParseNode<'a>) -> Result<usize, ParseError> {
        let message = "Number of columns should be a positive integer";
        let text = self.plain_text(arg, false, message)?;
        let is_number = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        if !is_number || text.bytes().all(|b| b == b'0') {
            return Err(ParseError::at(message, arg.loc()));
        }
        Ok(text.parse().unwrap_or(usize::MAX))
    }

    fn gathered(&mut self, name: &str, tags: Tags) -> Result<ParseNode<'a>, ParseError> {
        if name != "gathered" {
            self.check_display_mode(name)?;
        }
        const COLUMNS: &[Column] = &[Column::aligned('c')];
        let array = self.parse_array(Layout {
            columns: Some(COLUMNS),
            separation: Some(ColSeparation::Gather),
            add_jot: true,
            tags,
            keep_empty_row: true,
            ..Layout::new(Style::Display)
        })?;
        Ok(self.alloc_array(array))
    }

    fn equation(&mut self, name: &str, tags: Tags) -> Result<ParseNode<'a>, ParseError> {
        self.check_display_mode(name)?;
        let array = self.parse_array(Layout {
            tags,
            single_row: true,
            keep_empty_row: true,
            max_columns: Some(1),
            ..Layout::new(Style::Display)
        })?;
        Ok(self.alloc_array(array))
    }

    pub(super) fn alloc_array(&self, array: Array<'a>) -> ParseNode<'a> {
        ParseNode::Array(self.arena.alloc(array))
    }

    fn delimited(&self, left: &'a str, node: ParseNode<'a>, right: &'a str) -> ParseNode<'a> {
        ParseNode::LeftRight(self.arena.alloc(LeftRight {
            body: self.nodes_of(node),
            left,
            right,
            right_color: None,
        }))
    }

    /// Parse rows separated by `\\`, made of cells separated by `&`, up to `\end`.
    fn parse_array(&mut self, layout: Layout<'a>) -> Result<Array<'a>, ParseError> {
        self.gullet.macros.begin_group();
        if !layout.single_row {
            self.define_cr();
        }
        let stretch = match layout.stretch {
            Some(stretch) => stretch,
            None => self.array_stretch()?,
        };

        // Each cell is in its own group.
        self.gullet.macros.begin_group();
        let mut row = BumpVec::new_in(self.arena);
        let mut rows = BumpVec::new_in(self.arena);
        let mut row_gaps = BumpVec::new_in(self.arena);
        let mut lines = BumpVec::new_in(self.arena);
        let mut tags = BumpVec::new_in(self.arena);
        self.begin_row(layout.tags);
        lines.push(self.parse_lines()?);
        let break_on = if layout.single_row { "\\end" } else { "\\\\" };
        loop {
            let body = self.parse_expression(false, Some(break_on))?;
            self.gullet.macros.end_group();
            self.gullet.macros.begin_group();
            row.push(self.cell(&layout, row.len(), body));

            let next = self.fetch()?;
            match next.text {
                "&" => {
                    if layout.max_columns == Some(row.len()) {
                        self.report_too_many_columns(&layout, next)?;
                    }
                    self.consume();
                }
                "\\end" => {
                    let tag = self.end_row(layout.tags)?;
                    // An empty last row does not count, unless it means something.
                    let is_ignored = row.len() == 1
                        && body.is_empty()
                        && (!rows.is_empty() || !layout.keep_empty_row)
                        && matches!(tag, RowTag::None);
                    tags.push(tag);
                    if !is_ignored {
                        rows.push(row.into_bump_slice() as Nodes);
                    }
                    if lines.len() < rows.len() + 1 {
                        lines.push(&[]);
                    }
                    break;
                }
                "\\\\" => {
                    self.consume();
                    let size = if self.gullet.future()?.text == " " {
                        None
                    } else {
                        self.parse_size(true)?
                    };
                    row_gaps.push(size.map(size_of_node));
                    tags.push(self.end_row(layout.tags)?);
                    lines.push(self.parse_lines()?);
                    let row = std::mem::replace(&mut row, BumpVec::new_in(self.arena));
                    rows.push(row.into_bump_slice());
                    self.begin_row(layout.tags);
                }
                _ => {
                    return Err(ParseError::at(
                        "Expected & or \\\\ or \\cr or \\end",
                        next.loc,
                    ));
                }
            }
        }
        self.gullet.macros.end_group();
        self.gullet.macros.end_group();

        Ok(Array {
            rows: rows.into_bump_slice(),
            columns: layout.columns,
            separation: layout.separation,
            row_gaps: row_gaps.into_bump_slice(),
            lines_before_row: lines.into_bump_slice(),
            tags: (layout.tags != Tags::Forbidden).then(|| tags.into_bump_slice() as &[RowTag]),
            stretch,
            outer_space: layout.outer_space,
            add_jot: layout.add_jot,
        })
    }

    /// Make `\cr` the same as `\\`, but without an optional size.
    pub(super) fn define_cr(&mut self) {
        let macros = &mut self.gullet.macros;
        macros.set("\\cr", Some(Macro::Text("\\\\\\relax")));
    }

    fn array_stretch(&mut self) -> Result<f64, ParseError> {
        let Some(text) = self.gullet.expand_macro_as_text("\\arraystretch")? else {
            return Ok(1.0);
        };
        parse_float(&text)
            .filter(|stretch| *stretch > 0.0)
            .ok_or_else(|| ParseError::new(format!("Invalid \\arraystretch: {text}")))
    }

    fn cell(&self, layout: &Layout, index: usize, mut body: Nodes<'a>) -> ParseNode<'a> {
        if layout.pad_even_cells && index % 2 == 1 {
            let mut padded = BumpVec::with_capacity_in(body.len() + 1, self.arena);
            padded.push(ParseNode::from(&[] as Nodes));
            padded.extend_from_slice(body);
            body = padded.into_bump_slice();
        }
        ParseNode::Styling {
            body: self.arena.alloc_slice_copy(&[ParseNode::from(body)]),
            style: layout.style,
            reset_font: true,
        }
    }

    fn report_too_many_columns(&self, layout: &Layout, token: Token<'a>) -> Result<(), ParseError> {
        if layout.single_row || layout.separation.is_some() {
            return Err(ParseError::at("Too many tab characters: &", token.loc));
        }
        self.options.strict.report(
            "textEnv",
            "Too few columns specified in the {array} column argument.",
            None,
        )
    }

    /// Number the row, unless `\nonumber` redefines the macro.
    fn begin_row(&mut self, tags: Tags) {
        if tags == Tags::Auto {
            let macros = &mut self.gullet.macros;
            macros.set_global("\\@eqnsw", Some(Macro::Text("1")));
        }
    }

    fn end_row(&mut self, tags: Tags) -> Result<RowTag<'a>, ParseError> {
        if tags == Tags::Forbidden {
            return Ok(RowTag::None);
        }
        if self.gullet.macros.has("\\df@tag") {
            let tag = self.subparse(&[Token::new("\\df@tag", None)])?;
            self.gullet.macros.set_global("\\df@tag", None);
            return Ok(RowTag::Manual(tag));
        }
        let is_numbered = matches!(self.gullet.macros.get("\\@eqnsw"), Some(Macro::Text("1")));
        Ok(if tags == Tags::Auto && is_numbered {
            RowTag::Auto
        } else {
            RowTag::None
        })
    }

    /// Parse any `\hline` and `\hdashline`, and tell which ones are dashed.
    fn parse_lines(&mut self) -> Result<&'a [bool], ParseError> {
        let mut lines = BumpVec::new_in(self.arena);
        self.consume_spaces()?;
        // Comes from \cr.
        if self.fetch()?.text == "\\relax" {
            self.consume();
            self.consume_spaces()?;
        }
        while let text @ ("\\hline" | "\\hdashline") = self.fetch()?.text {
            lines.push(text == "\\hdashline");
            self.consume();
            self.consume_spaces()?;
        }
        Ok(lines.into_bump_slice())
    }
}

fn find_alignment(text: &str) -> Option<char> {
    match text {
        "l" => Some('l'),
        "c" => Some('c'),
        "r" => Some('r'),
        _ => None,
    }
}

/// Like JavaScript's `parseFloat`, which ignores what follows the number.
fn parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let digits = |at: usize| s[at..].bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(s.starts_with(['-', '+']));
    if s[sign..].starts_with("Infinity") {
        return s[..sign + 8].parse().ok();
    }
    let mut end = sign + digits(sign);
    if s[end..].starts_with('.') {
        end += 1 + digits(end + 1);
    }
    if s[end..].starts_with(['e', 'E']) {
        let start = end + 1 + usize::from(s[end + 1..].starts_with(['-', '+']));
        if digits(start) > 0 {
            end = start + digits(start);
        }
    }
    s[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats() {
        for (text, expected) in [
            ("1.5", Some(1.5)),
            (" -2.x", Some(-2.0)),
            (".5e", Some(0.5)),
            ("1e-1.2", Some(0.1)),
            ("+3e+", Some(3.0)),
            ("Infinityx", Some(f64::INFINITY)),
            (".", None),
            ("e5", None),
            ("", None),
        ] {
            assert_eq!(parse_float(text), expected, "{text:?}");
        }
    }
}
