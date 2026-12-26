//! The commutative diagrams of the `CD` environment, from KaTeX's `environments/cd.ts`.

use bumpalo::collections::Vec as BumpVec;

use super::Parser;
use crate::{
    data::{Group, Mode},
    error::ParseError,
    parse_node::{Array, ColSeparation, Column, MathClass, Nodes, ParseNode, Side, Style, Symbol},
};

impl<'a> Parser<'a> {
    /// Parse the content of the environment, up to `\end`.
    pub(super) fn commutative_diagram(&mut self) -> Result<ParseNode<'a>, ParseError> {
        let mut rows = BumpVec::new_in(self.arena);
        for (i, nodes) in self.parse_cd_rows()?.into_iter().enumerate() {
            let row = self.cd_row(nodes)?;
            rows.push(if i % 2 == 0 {
                row
            } else {
                // Only vertical arrows, separated by empty cells.
                row.get(1..row.len() - 1).unwrap_or_default()
            });
        }
        // KaTeX adds an empty row.
        rows.push(&[]);

        let column = Column::spaced('c', 0.25, 0.25);
        let columns = std::iter::repeat_n(column, rows[0].len());
        let no_lines: &[bool] = &[];
        let lines = std::iter::repeat_n(no_lines, rows.len() + 1);
        Ok(self.alloc_array(Array {
            columns: Some(BumpVec::from_iter_in(columns, self.arena).into_bump_slice()),
            lines_before_row: BumpVec::from_iter_in(lines, self.arena).into_bump_slice(),
            rows: rows.into_bump_slice(),
            separation: Some(ColSeparation::Cd),
            row_gaps: &[None],
            tags: None,
            stretch: 1.0,
            outer_space: false,
            add_jot: true,
        }))
    }

    fn parse_cd_rows(&mut self) -> Result<BumpVec<'a, Nodes<'a>>, ParseError> {
        let mut rows = BumpVec::new_in(self.arena);
        self.gullet.macros.begin_group();
        self.define_cr();
        self.gullet.macros.begin_group();
        loop {
            let nodes = self.parse_expression(false, Some("\\\\"))?;
            self.gullet.macros.end_group();
            self.gullet.macros.begin_group();
            let next = self.fetch()?;
            match next.text {
                "&" | "\\\\" => {
                    rows.push(nodes);
                    self.consume();
                }
                "\\end" => {
                    if !nodes.is_empty() {
                        rows.push(nodes);
                    }
                    break;
                }
                _ => {
                    return Err(ParseError::at("Expected \\\\ or \\cr or \\end", next.loc));
                }
            }
        }
        self.gullet.macros.end_group();
        self.gullet.macros.end_group();
        Ok(rows)
    }

    /// Split a row into cells and arrows, starting and ending with a cell.
    fn cd_row(&self, nodes: Nodes<'a>) -> Result<Nodes<'a>, ParseError> {
        let mut row = BumpVec::new_in(self.arena);
        let mut rest = nodes;
        while let Some(at) = rest.iter().position(is_arrow_start) {
            row.push(cd_cell(&rest[..at]));
            let (arrow, after) = self.cd_arrow(&rest[at + 1..])?;
            row.push(cd_cell(self.arena.alloc_slice_copy(&[arrow])));
            rest = after;
        }
        row.push(cd_cell(rest));
        Ok(row.into_bump_slice())
    }

    /// Read an arrow after its `@`, and return it with the nodes that follow.
    fn cd_arrow(&self, nodes: Nodes<'a>) -> Result<(ParseNode<'a>, Nodes<'a>), ParseError> {
        let Some((first, rest)) = nodes.split_first() else {
            // KaTeX throws an internal error.
            return Err(unknown_arrow(None));
        };
        let ParseNode::Symbol(Symbol { text: kind, .. }) = *first else {
            return Err(unknown_arrow(Some(first)));
        };
        let arrow = match kind {
            "=" => ParseNode::XArrow {
                label: "\\\\cdlongequal",
                body: None,
                below: None,
            },
            "|" => sized_arrow("\\Vert"),
            "." => ParseNode::Symbol(Symbol {
                text: " ",
                loc: None,
                group: Group::Textord,
                mode: Mode::Math,
            }),
            "<" | ">" | "A" | "V" => {
                let (first_label, end, rest) = cd_label(kind, first, rest)?;
                let (second_label, _, rest) = cd_label(kind, end, rest)?;
                let labels = [first_label, second_label].map(ParseNode::from);
                return Ok((self.labeled_arrow(kind, labels), rest));
            }
            _ => return Err(unknown_arrow(Some(first))),
        };
        Ok((arrow, rest))
    }

    fn labeled_arrow(&self, kind: &str, labels: [ParseNode<'a>; 2]) -> ParseNode<'a> {
        let [first, second] = self.arena.alloc(labels);
        let (first, second) = (&*first, &*second);
        let delim = match kind {
            "<" | ">" => {
                return ParseNode::XArrow {
                    label: if kind == "<" {
                        "\\\\cdleftarrow"
                    } else {
                        "\\\\cdrightarrow"
                    },
                    body: Some(first),
                    below: Some(second),
                };
            }
            "A" => "\\uparrow",
            _ => "\\downarrow",
        };
        let label = |side, label| ParseNode::CdLabel { side, label };
        let group = self.arena.alloc_slice_copy(&[
            label(Side::Left, first),
            sized_arrow(delim),
            label(Side::Right, second),
        ]);
        ParseNode::CdVertArrow(self.arena.alloc(ParseNode::from(group as Nodes)))
    }
}

/// Split the nodes at the end of a label, marked by the symbol of the arrow.
/// `start` is the symbol before the label.
#[allow(clippy::type_complexity)]
fn cd_label<'a>(
    kind: &str,
    start: &'a ParseNode<'a>,
    nodes: Nodes<'a>,
) -> Result<(Nodes<'a>, &'a ParseNode<'a>, Nodes<'a>), ParseError> {
    let mut error_node = start;
    for (i, node) in nodes.iter().enumerate() {
        if is_label_end(node, kind) {
            return Ok((&nodes[..i], node, &nodes[i + 1..]));
        }
        if is_arrow_start(node) {
            error_node = node;
            break;
        }
    }
    Err(ParseError::at(
        format!("Missing a {kind} character to complete a CD arrow."),
        error_node.loc(),
    ))
}

fn unknown_arrow(node: Option<&ParseNode>) -> ParseError {
    let message = "Expected one of \"<>AV=|.\" after @";
    ParseError::at(message, node.and_then(ParseNode::loc))
}

fn cd_cell<'a>(body: Nodes<'a>) -> ParseNode<'a> {
    ParseNode::Styling {
        body,
        style: Style::Display,
        reset_font: true,
    }
}

fn sized_arrow(delim: &str) -> ParseNode<'_> {
    ParseNode::DelimSizing {
        delim,
        size: 2,
        class: MathClass::Ord,
    }
}

fn is_arrow_start(node: &ParseNode) -> bool {
    matches!(node, ParseNode::Symbol(symbol)
        if symbol.group == Group::Textord && symbol.text == "@")
}

fn is_label_end(node: &ParseNode, kind: &str) -> bool {
    match node {
        ParseNode::Symbol(symbol) => {
            symbol.text == kind && matches!(node.type_name(), "mathord" | "atom")
        }
        _ => false,
    }
}
