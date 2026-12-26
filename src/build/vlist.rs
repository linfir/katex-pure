//! Vertical lists, from KaTeX's `buildCommon.ts`.

use bumpalo::{collections::Vec as BumpVec, vec as bump_vec};

use super::{
    Builder,
    css::Style,
    node::{Node, NodeRef},
};

/// An item of a vertical list.
/// Lists go from bottom to top.
#[derive(Debug)]
pub enum VItem<'a> {
    Kern(f64),
    Elem(VElem<'a>),
}

#[derive(Debug)]
pub struct VElem<'a> {
    pub node: NodeRef<'a>,
    /// In ems.
    pub margin_left: Option<f64>,
    pub margin_right: Option<f64>,
    pub classes: &'a [&'a str],
    pub style: Option<Style<'a>>,
}

impl<'a> VElem<'a> {
    pub fn new(node: NodeRef<'a>) -> Self {
        VElem {
            node,
            margin_left: None,
            margin_right: None,
            classes: &[],
            style: None,
        }
    }

    /// An element with an image that stretches.
    pub fn svg(node: NodeRef<'a>) -> Self {
        VElem {
            classes: &["svg-align"],
            ..VElem::new(node)
        }
    }

    fn size(&self) -> f64 {
        self.node.height + self.node.depth
    }
}

/// Where the baseline of a list is.
#[derive(Clone, Copy, Debug)]
pub enum Position {
    /// Height of the top of the list.
    Top(f64),
    /// Depth of the bottom of the list.
    Bottom(f64),
    /// How far below the baseline is the one of the first item, which must be an element.
    Shift(f64),
}

impl<'a> Builder<'a> {
    /// Build a list from elements and how far down to shift each one.
    pub fn shifted_vlist(&self, elems: impl IntoIterator<Item = (VElem<'a>, f64)>) -> NodeRef<'a> {
        let mut items = BumpVec::new_in(self.arena);
        let mut bottom = 0.0;
        let mut position = 0.0;
        let mut prev_size = 0.0;
        for (elem, shift) in elems {
            // In the same order as KaTeX, to get the same rounding.
            if items.is_empty() {
                position = -shift - elem.node.depth;
                bottom = position;
            } else {
                let diff = -shift - position - elem.node.depth;
                items.push(VItem::Kern(diff - prev_size));
                position += diff;
            }
            prev_size = elem.size();
            items.push(VItem::Elem(elem));
        }
        self.vlist(Position::Bottom(-bottom), items)
    }

    pub fn vlist(
        &self,
        position: Position,
        items: impl IntoIterator<Item = VItem<'a>>,
    ) -> NodeRef<'a> {
        let items = BumpVec::from_iter_in(items, self.arena);
        let bottom = match position {
            Position::Top(top) => items.iter().fold(top, |bottom, item| match item {
                VItem::Kern(size) => bottom - size,
                VItem::Elem(elem) => bottom - elem.size(),
            }),
            Position::Bottom(depth) => -depth,
            Position::Shift(shift) => match items.first() {
                Some(VItem::Elem(elem)) => -elem.node.depth - shift,
                _ => unreachable!("the first item must be an element"),
            },
        };

        // Each element gets a strut taller than all of them, to position it precisely.
        let strut_size = 2.0
            + items.iter().fold(0.0, |size: f64, item| match item {
                VItem::Kern(_) => size,
                VItem::Elem(elem) => size.max(elem.node.max_font_size).max(elem.node.height),
            });

        let mut children = BumpVec::new_in(self.arena);
        let (mut min, mut max, mut current) = (bottom, bottom, bottom);
        for item in items {
            match item {
                VItem::Kern(size) => current += size,
                VItem::Elem(elem) => {
                    let size = elem.size();
                    let depth = elem.node.depth;
                    let strut = self.empty_span(&["pstrut"]);
                    strut.set_em("height", strut_size);
                    let wrapper = bump_vec![in self.arena; strut, elem.node];
                    let wrapper = Node::span(self.arena, elem.classes, wrapper, None);
                    if let Some(style) = elem.style {
                        wrapper.style = style;
                    }
                    wrapper.set_em("top", -strut_size - current - depth);
                    if let Some(margin) = elem.margin_left {
                        wrapper.set_em("margin-left", margin);
                    }
                    if let Some(margin) = elem.margin_right {
                        wrapper.set_em("margin-right", margin);
                    }
                    children.push(wrapper);
                    current += size;
                }
            }
            min = current.min(min);
            max = current.max(max);
        }

        let list = Node::span(self.arena, &["vlist"], children, None);
        list.set_em("height", max);
        // A second row represents the depth.
        let table = if min < 0.0 {
            let depth_strut = self.wrap(&["vlist"], self.empty_span(&[]), None);
            depth_strut.set_em("height", -min);
            // Safari wants some content in the first row.
            let zero_width_space = Node::symbol(self.arena, "\u{200b}", &[]);
            let top_strut = self.wrap(&["vlist-s"], zero_width_space, None);
            let first = bump_vec![in self.arena; list, top_strut];
            let rows = bump_vec![in self.arena;
                Node::span(self.arena, &["vlist-r"], first, None),
                self.wrap(&["vlist-r"], depth_strut, None),
            ];
            Node::span(self.arena, &["vlist-t", "vlist-t2"], rows, None)
        } else {
            let row = self.wrap(&["vlist-r"], list, None);
            self.wrap(&["vlist-t"], row, None)
        };
        table.height = max;
        table.depth = -min;
        table
    }
}
