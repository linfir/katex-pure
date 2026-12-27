//! Lists of nodes and the space between them. Port of KaTeX's `buildHTML.ts`.

use bumpalo::{collections::Vec as BumpVec, vec as bump_vec};

use super::{
    Builder,
    css::Value,
    node::{Children, Glue, Kind, Node, NodeRef},
    options::Options,
};
use crate::{
    error::ParseError,
    parse_node::{Nodes, ParseNode},
    units::{Measurement, Unit},
};

/// How the nodes of an expression interact with what is around.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// The whole formula.
    Root,
    /// Nothing will be added on either side.
    Real,
    /// The nodes are followed by a closing delimiter.
    Delimited,
    /// The nodes will be part of a larger group, which will set the space between them.
    Partial,
}

/// Class of an atom, which determines the space around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomClass {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Inner,
}

impl AtomClass {
    fn find(class: &str) -> Option<Self> {
        Some(match class {
            "mord" => AtomClass::Ord,
            "mop" => AtomClass::Op,
            "mbin" => AtomClass::Bin,
            "mrel" => AtomClass::Rel,
            "mopen" => AtomClass::Open,
            "mclose" => AtomClass::Close,
            "mpunct" => AtomClass::Punct,
            "minner" => AtomClass::Inner,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            AtomClass::Ord => "mord",
            AtomClass::Op => "mop",
            AtomClass::Bin => "mbin",
            AtomClass::Rel => "mrel",
            AtomClass::Open => "mopen",
            AtomClass::Close => "mclose",
            AtomClass::Punct => "mpunct",
            AtomClass::Inner => "minner",
        }
    }

    fn of(node: &Node) -> Option<Self> {
        AtomClass::find(node.first_class()?)
    }

    /// Class of the last atom of a node.
    pub fn of_last(node: &Node) -> Option<Self> {
        match node.children().last() {
            Some(last) if node.is_partial_group() => AtomClass::of_last(last),
            _ => AtomClass::of(node),
        }
    }
}

/// Space between two atoms, in mu.
/// Rows and columns follow the order of `AtomClass`.
const SPACES: [[u8; 8]; 8] = [
    [0, 3, 4, 5, 0, 0, 0, 3],
    [3, 3, 0, 5, 0, 0, 0, 3],
    [4, 4, 0, 0, 4, 0, 0, 4],
    [5, 5, 0, 0, 5, 0, 0, 5],
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, 3, 4, 5, 0, 0, 0, 3],
    [3, 3, 0, 5, 3, 3, 3, 3],
    [3, 3, 4, 5, 3, 0, 3, 3],
];

/// The same in script and scriptscript styles.
fn tight_space(prev: AtomClass, next: AtomClass) -> u8 {
    use AtomClass::*;
    match (prev, next) {
        (Ord | Op | Close | Inner, Op) | (Op, Ord) => 3,
        _ => 0,
    }
}

/// Visits the atoms of an expression along with the previous one, ignoring explicit spaces.
/// Partial groups are transparent.
struct Atoms<'t, 'a> {
    is_root: bool,
    /// `None` at the start of a line.
    prev: Option<&'t Node<'a>>,
    /// The last node, even if it is a space.
    last: Option<&'t Node<'a>>,
}

impl<'t, 'a> Atoms<'t, 'a> {
    fn new(is_root: bool) -> Self {
        Atoms {
            is_root,
            prev: None,
            last: None,
        }
    }

    fn visit(&mut self, nodes: &'t [NodeRef<'a>], callback: &mut impl FnMut(&Self, &Node<'a>)) {
        for node in nodes {
            let node: &'t Node<'a> = node;
            if node.is_partial_group() {
                self.visit(node.children(), callback);
                continue;
            }
            if !node.has_class("mspace") {
                callback(self, node);
                self.prev = Some(node);
            } else if self.is_root && node.has_class("katex-newline") {
                self.prev = None;
            }
            self.last = Some(node);
        }
    }
}

/// Turn binary operators into ordinary atoms where they have no operand on a side.
/// See the TeXbook, rules 5 and 6 of appendix G.
fn demote_operators(nodes: &[NodeRef], is_root: bool) {
    use AtomClass::*;
    let mut atoms = Atoms::new(is_root);
    atoms.visit(nodes, &mut |atoms, node| {
        let class = AtomClass::of(node);
        // At the start of a line there is no previous atom, unlike before one without a class.
        let prev = atoms.prev.map(AtomClass::of);
        if let (Some(prev), Some(Some(Bin)), Some(Rel | Close | Punct)) = (atoms.prev, prev, class)
        {
            prev.is_demoted.set(true);
        } else if class == Some(Bin)
            && matches!(prev, None | Some(Some(Bin | Open | Rel | Op | Punct)))
        {
            node.is_demoted.set(true);
        }
    });
    if let Some(last) = atoms.prev.filter(|node| AtomClass::of(node) == Some(Bin)) {
        last.is_demoted.set(true);
    }
}

impl<'a> Builder<'a> {
    /// Build nodes and set the space between them, unless they are a partial group.
    /// Fragments are replaced by their content.
    pub fn expression(
        &self,
        nodes: Nodes<'a>,
        options: &Options<'a>,
        kind: GroupKind,
    ) -> Result<Children<'a>, ParseError> {
        let mut children = BumpVec::with_capacity_in(nodes.len(), self.arena);
        for node in nodes {
            let child = self.group(node, options)?;
            match &mut child.kind {
                Kind::Fragment { children: inner } => children.append(inner),
                _ => children.push(child),
            }
        }
        self.combine_symbols(&mut children);
        if kind == GroupKind::Partial {
            return Ok(children);
        }

        let glue_options = match nodes {
            [ParseNode::Sizing { size, .. }] => options.having_size(*size),
            [ParseNode::Styling { style, .. }] => options.having_style((*style).into()),
            _ => *options,
        };
        let is_root = kind == GroupKind::Root;
        demote_operators(&children, is_root);
        // The closing delimiter has the outer style.
        let has_end_glue = kind == GroupKind::Delimited && !options.style.is_tight();
        self.add_glue(&children, &glue_options, is_root, has_end_glue);
        Ok(children)
    }

    fn add_glue(
        &self,
        nodes: &[NodeRef<'a>],
        options: &Options<'a>,
        is_root: bool,
        has_end_glue: bool,
    ) {
        let make_glue = |space: u8| -> &'a Glue {
            let size = Measurement {
                number: space.into(),
                unit: Unit::Mu,
            };
            self.arena.alloc(Glue {
                size: self.em_size(size, options),
                is_tight: options.style.is_tight(),
                color: options.css_color(),
            })
        };
        // Only depends on the space, so share it between nodes.
        let mut cache: [Option<&'a Glue>; 6] = [None; 6];
        let mut atoms = Atoms::new(is_root);
        atoms.visit(nodes, &mut |atoms, node| {
            let (Some(prev), Some(class), Some(last)) = (
                atoms.prev.and_then(AtomClass::of),
                AtomClass::of(node),
                atoms.last,
            ) else {
                return;
            };
            let space = if node.has_class("mtight") {
                tight_space(prev, class)
            } else {
                SPACES[prev as usize][class as usize]
            };
            if space == 0 {
                return;
            }
            let glue = cache[usize::from(space)].get_or_insert_with(|| make_glue(space));
            last.glue.set(Some(glue));
        });
        // The only space before a closing delimiter is after punctuation.
        if has_end_glue
            && atoms.prev.and_then(AtomClass::of) == Some(AtomClass::Punct)
            && let Some(last) = atoms.last
        {
            last.glue.set(Some(make_glue(3)));
        }
    }

    /// Build the whole formula.
    pub fn root(&self, nodes: Nodes<'a>, options: &Options<'a>) -> Result<NodeRef<'a>, ParseError> {
        let (nodes, tag) = match nodes {
            [ParseNode::Tag { body, tag }] => (*body, Some(*tag)),
            _ => (nodes, None),
        };
        let mut expression = self.expression(nodes, options, GroupKind::Root)?;
        // An environment with equation numbers.
        let numbers = match &expression[..] {
            [_, last] if last.has_class("katex-tag") => expression.pop(),
            _ => None,
        };

        // Lines can only break after a relation or a binary operator.
        let mut children = BumpVec::new_in(self.arena);
        let mut parts = BumpVec::new_in(self.arena);
        let mut nodes = expression.into_iter().peekable();
        let finish = |children: &mut Children<'a>, parts: &mut Children<'a>| {
            if !parts.is_empty() {
                let parts = std::mem::replace(parts, BumpVec::new_in(self.arena));
                children.push(self.unbreakable(parts, options, "katex-base"));
            }
        };
        while let Some(node) = nodes.next() {
            if node.has_class("katex-newline") {
                finish(&mut children, &mut parts);
                children.push(node);
                continue;
            }
            let can_break = ["mbin", "mrel", "allowbreak"]
                .iter()
                .any(|class| node.has_class(class));
            parts.push(node);
            if can_break {
                let mut is_forbidden = false;
                while let Some(space) = nodes
                    .next_if(|next| next.has_class("mspace") && !next.has_class("katex-newline"))
                {
                    is_forbidden |= space.has_class("nobreak");
                    parts.push(space);
                }
                if !is_forbidden {
                    finish(&mut children, &mut parts);
                }
            }
        }
        finish(&mut children, &mut parts);

        let has_tag = tag.is_some();
        if let Some(tag) = tag {
            let tag = self.expression(tag, options, GroupKind::Real)?;
            children.push(self.unbreakable(tag, options, "katex-tag"));
        } else {
            children.extend(numbers);
        }

        let root = Node::span(self.arena, &["katex-html"], children, None);
        root.set_attributes(&[("aria-hidden", "true")]);
        let (height, depth) = (root.height, root.depth);
        // Align the tag with the formula.
        if has_tag
            && let Kind::Span { children, .. } = &mut root.kind
            && let Some(tag) = children.last_mut()
            && let Kind::Span { children, .. } = &mut tag.kind
        {
            set_strut_size(children[0], height, depth);
        }
        Ok(root)
    }

    /// Wrap nodes with a strut of their height and depth.
    fn unbreakable(
        &self,
        nodes: Children<'a>,
        options: &Options<'a>,
        class: &'static str,
    ) -> NodeRef<'a> {
        let strut = self.empty_span(&["katex-strut"]);
        let mut children = bump_vec![in self.arena; strut];
        children.extend(nodes);
        let body = Node::span(self.arena, &[class], children, Some(options));
        if class == "katex-tag" {
            // KaTeX replaces all the classes.
            body.classes.truncate(1);
        }
        let (height, depth) = (body.height, body.depth);
        if let Kind::Span { children, .. } = &mut body.kind {
            set_strut_size(children[0], height, depth);
        }
        body
    }

    /// Wrap a fragment in a span, since it cannot have classes or a style.
    pub fn unwrap_fragment(&self, node: NodeRef<'a>, options: &Options<'a>) -> NodeRef<'a> {
        match node.kind {
            Kind::Fragment { .. } => self.wrap(&[], node, Some(options)),
            _ => node,
        }
    }

    /// The HTML that replaces a formula with an error.
    pub fn error(&self, tex: &'a str, error: &ParseError, color: &str) -> NodeRef<'a> {
        let node = self.wrap(&["katex-error"], Node::symbol(self.arena, tex, &[]), None);
        let title = format!("ParseError: {error}");
        let style = format!("color:{color}");
        node.set_attributes(self.arena.alloc([
            ("title", &*self.arena.alloc_str(&title)),
            ("style", &*self.arena.alloc_str(&style)),
        ]));
        node
    }

    pub fn glue(&self, size: Measurement, options: &Options<'a>) -> NodeRef<'a> {
        let node = self.empty_span(&["mspace"]);
        node.apply(options);
        node.set_style("margin-right", Value::Em(self.em_size(size, options)));
        node
    }
}

pub fn set_strut_size(strut: &mut Node, height: f64, depth: f64) {
    strut.set_em("height", height + depth);
    if depth != 0.0 {
        strut.set_em("vertical-align", -depth);
    }
}
