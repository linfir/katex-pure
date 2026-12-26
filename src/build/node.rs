//! The tree of boxes that becomes HTML. Port of KaTeX's `domTree.ts`.

use std::cell::Cell;

use bumpalo::{Bump, collections::Vec as BumpVec};

use super::{
    css::{self, Style, Value, write_em, write_escaped, write_property},
    options::Options,
    svg::Svg,
};
use crate::data;

pub type NodeRef<'a> = &'a mut Node<'a>;
pub type Children<'a> = BumpVec<'a, NodeRef<'a>>;

#[derive(Debug)]
pub struct Node<'a> {
    pub kind: Kind<'a>,
    /// The first one is often the math class.
    /// Unlike in KaTeX, none is empty.
    pub classes: BumpVec<'a, &'a str>,
    pub style: Style<'a>,
    /// Sizes are in ems.
    pub height: f64,
    pub depth: f64,
    pub max_font_size: f64,
    /// Italic correction, for symbols and what is made of one.
    pub italic: f64,
    /// A binary operator that its neighbors turn into an ordinary atom.
    pub is_demoted: Cell<bool>,
    /// Space added after the node because of its neighbors.
    pub glue: Cell<Option<&'a Glue<'a>>>,
    /// Set for a `\middle`, which `\left` and `\right` build again with their size.
    pub middle: Option<&'a Middle<'a>>,
}

#[derive(Debug)]
pub struct Middle<'a> {
    pub delim: &'a str,
    pub options: Options<'a>,
}

#[derive(Debug)]
pub enum Kind<'a> {
    Symbol(Symbol<'a>),
    Span {
        /// Name of the HTML element.
        tag: &'static str,
        children: Children<'a>,
        attributes: BumpVec<'a, (&'a str, &'a str)>,
    },
    /// Children without an element of their own.
    Fragment {
        children: Children<'a>,
    },
    Svg(&'a Svg<'a>),
    Strikes(Strikes),
    Image {
        src: &'a str,
        alt: &'a str,
    },
}

/// An image with the diagonals of its box.
#[derive(Clone, Copy, Debug)]
pub struct Strikes {
    pub height: f64,
    /// The one from the top left.
    pub is_down: bool,
    /// The one from the bottom left.
    pub is_up: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Symbol<'a> {
    pub text: &'a str,
    pub skew: f64,
    pub width: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Glue<'a> {
    pub size: f64,
    pub is_tight: bool,
    pub color: Option<&'a str>,
}

impl<'a> Node<'a> {
    pub fn new(arena: &'a Bump, kind: Kind<'a>, classes: &[&'a str]) -> NodeRef<'a> {
        let mut list = BumpVec::with_capacity_in(classes.len() + 1, arena);
        list.extend_from_slice(classes);
        arena.alloc(Node {
            kind,
            classes: list,
            style: BumpVec::new_in(arena),
            height: 0.0,
            depth: 0.0,
            max_font_size: 0.0,
            italic: 0.0,
            is_demoted: Cell::new(false),
            glue: Cell::new(None),
            middle: None,
        })
    }

    /// A symbol without dimensions.
    pub fn symbol(arena: &'a Bump, text: &'a str, classes: &[&'a str]) -> NodeRef<'a> {
        let text = match text {
            "\u{ee}" => "\u{131}\u{302}",
            "\u{ef}" => "\u{131}\u{308}",
            "\u{ed}" => "\u{131}\u{301}",
            "\u{ec}" => "\u{131}\u{300}",
            _ => text,
        };
        let symbol = Symbol {
            text,
            skew: 0.0,
            width: 0.0,
        };
        let node = Node::new(arena, Kind::Symbol(symbol), classes);
        let script = text.chars().next().and_then(data::script_of);
        node.classes.extend(script.map(fallback_class));
        node
    }

    /// A span sized after its children.
    /// `options` give it a color, and a class if the style is tight.
    pub fn span(
        arena: &'a Bump,
        classes: &[&'a str],
        children: Children<'a>,
        options: Option<&Options<'a>>,
    ) -> NodeRef<'a> {
        let attributes = BumpVec::new_in(arena);
        let kind = Kind::Span {
            tag: "span",
            children,
            attributes,
        };
        let node = Node::new(arena, kind, classes);
        node.fit_children();
        if let Some(options) = options {
            node.apply(options);
        }
        node
    }

    pub fn fragment(arena: &'a Bump, children: Children<'a>) -> NodeRef<'a> {
        let node = Node::new(arena, Kind::Fragment { children }, &[]);
        node.fit_children();
        node
    }

    pub fn apply(&mut self, options: &Options<'a>) {
        if options.style.is_tight() {
            self.classes.push("mtight");
        }
        if let Some(color) = options.css_color() {
            self.set_style("color", Value::Str(color));
        }
    }

    fn fit_children(&mut self) {
        let (mut height, mut depth, mut max_font_size) = (0.0, 0.0, 0.0);
        for child in self.children() {
            height = child.height.max(height);
            depth = child.depth.max(depth);
            max_font_size = child.max_font_size.max(max_font_size);
        }
        self.height = height;
        self.depth = depth;
        self.max_font_size = max_font_size;
    }

    pub fn children(&self) -> &[NodeRef<'a>] {
        match &self.kind {
            Kind::Symbol(_) | Kind::Svg(_) | Kind::Strikes(_) | Kind::Image { .. } => &[],
            Kind::Span { children, .. } | Kind::Fragment { children } => children,
        }
    }

    pub fn set_style(&mut self, name: &'static str, value: Value<'a>) {
        css::set(&mut self.style, name, value);
    }

    pub fn set_em(&mut self, name: &'static str, value: f64) {
        self.set_style(name, Value::Em(value));
    }

    pub fn set_attribute(&mut self, name: &'a str, value: &'a str) {
        match &mut self.kind {
            Kind::Span { attributes, .. } => attributes.push((name, value)),
            _ => unreachable!("only spans have attributes"),
        }
    }

    /// The classes, after the change of binary operators into ordinary atoms.
    fn final_classes(&self) -> impl Iterator<Item = &'a str> {
        let is_demoted = self.is_demoted.get();
        self.classes.iter().enumerate().map(
            move |(i, class)| {
                if i == 0 && is_demoted { "mord" } else { class }
            },
        )
    }

    pub fn first_class(&self) -> Option<&'a str> {
        self.final_classes().next()
    }

    pub fn has_class(&self, name: &str) -> bool {
        self.final_classes().any(|class| class == name)
    }

    /// Whether the node is transparent when determining the spacing around atoms.
    pub fn is_partial_group(&self) -> bool {
        match self.kind {
            Kind::Fragment { .. } => true,
            Kind::Span { tag, .. } => tag == "a" || self.has_class("enclosing"),
            _ => false,
        }
    }

    /// Write the node as HTML, followed by its glue.
    pub fn write(&self, out: &mut String) {
        match &self.kind {
            Kind::Symbol(symbol) => {
                let has_italic = self.italic > 0.0;
                if self.classes.is_empty() && self.style.is_empty() && !has_italic {
                    write_escaped(symbol.text, out);
                } else {
                    out.push_str("<span");
                    self.write_classes(out);
                    self.write_style(has_italic.then_some(self.italic), out);
                    out.push('>');
                    write_escaped(symbol.text, out);
                    out.push_str("</span>");
                }
            }
            Kind::Span {
                tag,
                children,
                attributes,
            } => {
                out.push('<');
                out.push_str(tag);
                self.write_classes(out);
                self.write_style(None, out);
                for (name, value) in attributes {
                    out.push(' ');
                    out.push_str(name);
                    out.push_str("=\"");
                    write_escaped(value, out);
                    out.push('"');
                }
                out.push('>');
                write_all(children, out);
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
            Kind::Fragment { children } => write_all(children, out),
            Kind::Svg(svg) => svg.write(out),
            Kind::Strikes(strikes) => strikes.write(out),
            Kind::Image { src, alt } => {
                out.push_str("<img src=\"");
                write_escaped(src, out);
                out.push_str("\" alt=\"");
                write_escaped(alt, out);
                out.push('"');
                self.write_style(None, out);
                // The quote is a mistake of KaTeX.
                out.push_str("'/>");
            }
        }
        if let Some(glue) = self.glue.get() {
            glue.write(out);
        }
    }

    fn write_classes(&self, out: &mut String) {
        if self.classes.is_empty() {
            return;
        }
        out.push_str(" class=\"");
        for (i, class) in self.final_classes().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            write_escaped(class, out);
        }
        out.push('"');
    }

    fn write_style(&self, italic: Option<f64>, out: &mut String) {
        if self.style.is_empty() && italic.is_none() {
            return;
        }
        out.push_str(" style=\"");
        if let Some(italic) = italic {
            write_property("margin-right", Value::Em(italic), out);
        }
        for (name, value) in &self.style {
            write_property(name, *value, out);
        }
        out.push('"');
    }
}

impl Strikes {
    fn write(&self, out: &mut String) {
        out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\" height=\"");
        write_em(self.height, out);
        out.push_str("\">");
        let mut line = |y1, y2| {
            out.push_str("<line x1=\"0\" y1=\"");
            out.push_str(y1);
            out.push_str("\" x2=\"100%\" y2=\"");
            out.push_str(y2);
            out.push_str("\" stroke-width=\"0.046em\"/>");
        };
        if self.is_down {
            line("0", "100%");
        }
        if self.is_up {
            line("100%", "0");
        }
        out.push_str("</svg>");
    }
}

impl Glue<'_> {
    fn write(&self, out: &mut String) {
        out.push_str("<span class=\"mspace");
        if self.is_tight {
            out.push_str(" mtight");
        }
        out.push_str("\" style=\"");
        if let Some(color) = self.color {
            write_property("color", Value::Str(color), out);
        }
        write_property("margin-right", Value::Em(self.size), out);
        out.push_str("\"></span>");
    }
}

fn write_all(nodes: &[NodeRef], out: &mut String) {
    for node in nodes {
        node.write(out);
    }
}

/// Class that selects a font for a script that KaTeX's own ones lack.
fn fallback_class(script: &str) -> &'static str {
    match script {
        "latin" => "latin_fallback",
        "cyrillic" => "cyrillic_fallback",
        "armenian" => "armenian_fallback",
        "brahmic" => "brahmic_fallback",
        "georgian" => "georgian_fallback",
        "cjk" => "cjk_fallback",
        "hangul" => "hangul_fallback",
        _ => unreachable!("unknown script {script}"),
    }
}
