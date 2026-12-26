//! Arrays, from KaTeX's `environments/array.ts`.

use bumpalo::{
    collections::{String as BumpString, Vec as BumpVec},
    vec as bump_vec,
};

use super::{
    Builder,
    css::{Value, write_em},
    expression::GroupKind,
    node::{Children, Node, NodeRef},
    options::{MathStyle, Options},
    vlist::VElem,
};
use crate::{
    error::ParseError,
    parse_node::{Array, ColSeparation, Column, RowTag},
    units::{Measurement, Unit},
};

#[derive(Debug)]
struct Row<'a> {
    /// Taken when their column is built.
    cells: BumpVec<'a, Option<NodeRef<'a>>>,
    height: f64,
    depth: f64,
    /// Distance from the top of the array to the baseline.
    position: f64,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    position: f64,
    is_dashed: bool,
}

impl<'a> Builder<'a> {
    pub fn array(
        &self,
        array: &Array<'a>,
        options: &Options<'a>,
    ) -> Result<NodeRef<'a>, ParseError> {
        let metrics = options.metrics();
        let thickness = metrics.array_rule_width;

        // Dimensions are the ones of LaTeX, with the names of its registers.
        let pt = 1.0 / metrics.pt_per_em;
        let col_sep = if array.separation == Some(ColSeparation::Small) {
            // LaTeX sets the whole array in scriptstyle, unlike here.
            let script = options.having_style(MathStyle::SCRIPT);
            0.2778 * (script.multiplier() / options.multiplier())
        } else {
            5.0 * pt
        };
        let baseline_skip = if array.separation == Some(ColSeparation::Cd) {
            let size = Measurement {
                number: 3.0,
                unit: Unit::Ex,
            };
            self.em_size(size, options)
        } else {
            12.0 * pt
        };
        let jot = 3.0 * pt;
        let row_skip = array.stretch * baseline_skip;
        let strut_height = 0.7 * row_skip;
        let strut_depth = 0.3 * row_skip;

        let mut total_height = 0.0;
        let mut lines = BumpVec::new_in(self.arena);
        let mut add_lines = |i: usize, total_height: &mut f64| {
            let dashes = array.lines_before_row.get(i).copied().unwrap_or_default();
            for (i, is_dashed) in dashes.iter().enumerate() {
                if i > 0 {
                    *total_height += 0.25;
                }
                lines.push(Line {
                    position: *total_height,
                    is_dashed: *is_dashed,
                });
            }
        };
        add_lines(0, &mut total_height);

        let mut rows = BumpVec::with_capacity_in(array.rows.len(), self.arena);
        for (i, nodes) in array.rows.iter().enumerate() {
            let mut height = strut_height;
            let mut depth = strut_depth;
            let mut cells = BumpVec::with_capacity_in(nodes.len(), self.arena);
            for node in *nodes {
                let cell = self.group(node, options)?;
                height = cell.height.max(height);
                depth = cell.depth.max(depth);
                cells.push(Some(cell));
            }
            let mut gap = 0.0;
            if let Some(size) = array.row_gaps.get(i).copied().flatten() {
                gap = self.em_size(size, options);
                if gap > 0.0 {
                    depth = depth.max(gap + strut_depth);
                    gap = 0.0;
                }
            }
            if array.add_jot && i + 1 < array.rows.len() {
                depth += jot;
            }
            total_height += height;
            rows.push(Row {
                cells,
                height,
                depth,
                position: total_height,
            });
            total_height += depth + gap;
            add_lines(i + 1, &mut total_height);
        }

        let offset = total_height / 2.0 + metrics.axis_height;
        let tags = self.row_tags(array, &rows, offset, options)?;

        let mut columns = BumpVec::new_in(self.arena);
        let mut specs = array.columns.unwrap_or_default().iter().peekable();
        let num_columns = array.num_columns();
        let mut i = 0;
        // Go on after the last column for the separators at the end.
        while i < num_columns || specs.peek().is_some() {
            let mut is_first = true;
            while let Some(Column::Separator { is_dashed }) =
                specs.next_if(|spec| matches!(spec, Column::Separator { .. }))
            {
                if !is_first {
                    self.push_space(&mut columns, metrics.double_rule_sep);
                }
                is_first = false;
                let separator = self.empty_span(&["vertical-separator"]);
                separator.apply(options);
                separator.set_em("height", total_height);
                separator.set_em("border-right-width", thickness);
                let line = if *is_dashed { "dashed" } else { "solid" };
                separator.set_style("border-right-style", Value::Str(line));
                let mut margin = BumpString::from_str_in("0 ", self.arena);
                let mut size = String::new();
                write_em(-thickness / 2.0, &mut size);
                margin.push_str(&size);
                separator.set_style("margin", Value::Str(margin.into_bump_str()));
                let shift = total_height - offset;
                if shift != 0.0 {
                    separator.set_em("vertical-align", -shift);
                }
                columns.push(separator);
            }

            let (align, pregap, postgap) = match specs.next() {
                Some(Column::Align {
                    align,
                    pregap,
                    postgap,
                }) => (*align, *pregap, *postgap),
                _ => ('c', None, None),
            };
            if i < num_columns {
                if i > 0 || array.outer_space {
                    self.push_space(&mut columns, pregap.unwrap_or(col_sep));
                }
                let cells = rows.iter_mut().filter_map(|row| {
                    let cell = row.cells.get_mut(i)?.take()?;
                    cell.height = row.height;
                    cell.depth = row.depth;
                    Some((VElem::new(cell), row.position - offset))
                });
                let list = self.shifted_vlist(cells);
                let class = match align {
                    'l' => "col-align-l",
                    'r' => "col-align-r",
                    _ => "col-align-c",
                };
                columns.push(self.wrap(&[class], list, None));
                if i + 1 < num_columns || array.outer_space {
                    self.push_space(&mut columns, postgap.unwrap_or(col_sep));
                }
            }
            i += 1;
        }

        let mut table = Node::span(self.arena, &["mtable"], columns, None);
        if !lines.is_empty() {
            let lines = lines.iter().rev().map(|line| {
                let class = if line.is_dashed {
                    "katex-hdashline"
                } else {
                    "katex-hline"
                };
                let node = self.line(class, thickness, options);
                (VElem::new(node), line.position - offset)
            });
            table = self.shifted_vlist(std::iter::once((VElem::new(table), 0.0)).chain(lines));
        }
        Ok(match tags {
            Some(tags) => {
                let tags = self.wrap(&["katex-tag"], tags, Some(options));
                Node::fragment(self.arena, bump_vec![in self.arena; table, tags])
            }
            None => self.wrap(&["mord"], table, Some(options)),
        })
    }

    fn push_space(&self, columns: &mut Children<'a>, width: f64) {
        if width != 0.0 {
            let space = self.empty_span(&["arraycolsep"]);
            space.set_em("width", width);
            columns.push(space);
        }
    }

    /// Build the column of tags and equation numbers, if there are any.
    fn row_tags(
        &self,
        array: &Array<'a>,
        rows: &[Row<'a>],
        offset: f64,
        options: &Options<'a>,
    ) -> Result<Option<NodeRef<'a>>, ParseError> {
        let tags = array.tags.unwrap_or_default();
        if tags.iter().all(|tag| matches!(tag, RowTag::None)) {
            return Ok(None);
        }
        let mut elems = BumpVec::with_capacity_in(rows.len(), self.arena);
        for (row, tag) in rows.iter().zip(tags) {
            let node = match tag {
                // CSS counts the equations.
                RowTag::Auto => {
                    let node = self.empty_span(&["eqn-num"]);
                    node.apply(options);
                    node
                }
                RowTag::None => {
                    let node = self.empty_span(&[]);
                    node.apply(options);
                    node
                }
                RowTag::Manual(tag) => {
                    let children = self.expression(tag, options, GroupKind::Real)?;
                    Node::span(self.arena, &[], children, Some(options))
                }
            };
            node.height = row.height;
            node.depth = row.depth;
            elems.push((VElem::new(node), row.position - offset));
        }
        Ok(Some(self.shifted_vlist(elems)))
    }
}
