//! Images that stretch with their content, from KaTeX's `stretchy.ts`.

use bumpalo::collections::Vec as BumpVec;

use super::{
    Builder,
    css::Value,
    node::{Node, NodeRef},
    options::Options,
    svg::{Svg, fixed_path},
};
use crate::parse_node::{OrdGroup, ParseNode};

/// An image made of one to three paths, which are cut to the width of the content.
#[derive(Clone, Copy, Debug)]
struct Stretchy {
    paths: &'static [&'static str],
    min_width: f64,
    /// In thousandths of an em.
    height: f64,
}

/// `label` is the name of a command without its backslash.
fn find_stretchy(label: &str) -> Stretchy {
    let (paths, min_width, height): (&[&str], f64, f64) = match label {
        "overrightarrow" | "underrightarrow" => (&["rightarrow"], 0.888, 522.0),
        "overleftarrow" | "underleftarrow" => (&["leftarrow"], 0.888, 522.0),
        "xrightarrow" => (&["rightarrow"], 1.469, 522.0),
        "\\cdrightarrow" => (&["rightarrow"], 3.0, 522.0),
        "xleftarrow" => (&["leftarrow"], 1.469, 522.0),
        "\\cdleftarrow" => (&["leftarrow"], 3.0, 522.0),
        "Overrightarrow" => (&["doublerightarrow"], 0.888, 560.0),
        "xRightarrow" => (&["doublerightarrow"], 1.526, 560.0),
        "xLeftarrow" => (&["doubleleftarrow"], 1.526, 560.0),
        "overleftharpoon" | "xleftharpoonup" => (&["leftharpoon"], 0.888, 522.0),
        "xleftharpoondown" => (&["leftharpoondown"], 0.888, 522.0),
        "overrightharpoon" | "xrightharpoonup" => (&["rightharpoon"], 0.888, 522.0),
        "xrightharpoondown" => (&["rightharpoondown"], 0.888, 522.0),
        "xlongequal" => (&["longequal"], 0.888, 334.0),
        "\\cdlongequal" => (&["longequal"], 3.0, 334.0),
        "xtwoheadleftarrow" => (&["twoheadleftarrow"], 0.888, 334.0),
        "xtwoheadrightarrow" => (&["twoheadrightarrow"], 0.888, 334.0),
        "overleftrightarrow" | "underleftrightarrow" => {
            (&["leftarrow", "rightarrow"], 0.888, 522.0)
        }
        "overbrace" => (&["leftbrace", "midbrace", "rightbrace"], 1.6, 548.0),
        "underbrace" => (
            &["leftbraceunder", "midbraceunder", "rightbraceunder"],
            1.6,
            548.0,
        ),
        "xleftrightarrow" => (&["leftarrow", "rightarrow"], 1.75, 522.0),
        "xLeftrightarrow" => (&["doubleleftarrow", "doublerightarrow"], 1.75, 560.0),
        "xrightleftharpoons" => (&["leftharpoondownplus", "rightharpoonplus"], 1.75, 716.0),
        "xleftrightharpoons" => (&["leftharpoonplus", "rightharpoondownplus"], 1.75, 716.0),
        "xhookleftarrow" => (&["leftarrow", "righthook"], 1.08, 522.0),
        "xhookrightarrow" => (&["lefthook", "rightarrow"], 1.08, 522.0),
        "overlinesegment" | "underlinesegment" => {
            (&["leftlinesegment", "rightlinesegment"], 0.888, 522.0)
        }
        "overbracket" => (&["leftbracketover", "rightbracketover"], 1.6, 440.0),
        "underbracket" => (&["leftbracketunder", "rightbracketunder"], 1.6, 410.0),
        "overgroup" => (&["leftgroup", "rightgroup"], 0.888, 342.0),
        "undergroup" => (&["leftgroupunder", "rightgroupunder"], 0.888, 342.0),
        "xmapsto" => (&["leftmapsto", "rightarrow"], 1.5, 522.0),
        "xtofrom" => (&["leftToFrom", "rightToFrom"], 1.75, 528.0),
        "xrightleftarrows" => (&["baraboveleftarrow", "rightarrowabovebar"], 1.75, 901.0),
        "xrightequilibrium" => (
            &["baraboveshortleftharpoon", "rightharpoonaboveshortbar"],
            1.75,
            716.0,
        ),
        "xleftequilibrium" => (
            &["shortbaraboveleftharpoon", "shortrightharpoonabovebar"],
            1.75,
            716.0,
        ),
        _ => unreachable!("no image for {label}"),
    };
    Stretchy {
        paths,
        min_width,
        height,
    }
}

/// Image of a wide accent: its path, then the width and height of its view box and its height.
fn wide_accent(label: &str, base: &ParseNode) -> Option<(&'static str, f64, f64, f64)> {
    let num_chars = match base {
        ParseNode::OrdGroup(OrdGroup { body, .. }) => body.len(),
        _ => 1,
    };
    // Images get taller as they get wider.
    let i = match num_chars {
        0 | 1 => 0,
        2 | 3 => 1,
        4 | 5 => 2,
        _ => 3,
    };
    const HATS: [(f64, f64, f64); 4] = [
        (1062.0, 239.0, 0.24),
        (2364.0, 300.0, 0.3),
        (2364.0, 360.0, 0.3),
        (2364.0, 420.0, 0.42),
    ];
    const TILDES: [(f64, f64, f64); 4] = [
        (600.0, 260.0, 0.26),
        (1033.0, 286.0, 0.286),
        (2339.0, 306.0, 0.3),
        (2340.0, 312.0, 0.34),
    ];
    let (paths, sizes) = match label {
        "widehat" => (["widehat1", "widehat2", "widehat3", "widehat4"], HATS),
        "widecheck" => (
            ["widecheck1", "widecheck2", "widecheck3", "widecheck4"],
            HATS,
        ),
        "widetilde" | "utilde" => (["tilde1", "tilde2", "tilde3", "tilde4"], TILDES),
        _ => return None,
    };
    let (width, view_height, height) = sizes[i];
    Some((paths[i], width, view_height, height))
}

impl<'a> Builder<'a> {
    /// Build the image of a command such as `\overbrace`, given with its backslash.
    /// `base` is what an accent is on.
    pub fn stretchy(
        &self,
        label: &str,
        base: Option<&ParseNode<'a>>,
        options: &Options<'a>,
    ) -> NodeRef<'a> {
        let label = &label[1..];
        if let Some((path, view_width, view_height, height)) =
            base.and_then(|base| wide_accent(label, base))
        {
            let svg = Svg {
                width: Value::Str("100%"),
                height,
                has_fixed_width: false,
                view_width,
                view_height,
                aspect_ratio: Some("none"),
                path: fixed_path(path),
            };
            let node = self.svg_span(&[], svg, options);
            node.height = height;
            node.set_em("height", height);
            return node;
        }

        let image = find_stretchy(label);
        let height = image.height / 1000.0;
        // How to cut each path.
        let parts: &[(&str, &str)] = match image.paths {
            // The arrowhead must stay visible.
            [path] if path.contains("right") => &[("hide-tail", "xMaxYMin slice")],
            [_] => &[("hide-tail", "xMinYMin slice")],
            [_, _] => &[
                ("halfarrow-left", "xMinYMin slice"),
                ("halfarrow-right", "xMaxYMin slice"),
            ],
            _ => &[
                ("brace-left", "xMinYMin slice"),
                ("brace-center", "xMidYMin slice"),
                ("brace-right", "xMaxYMin slice"),
            ],
        };
        let mut spans = BumpVec::with_capacity_in(parts.len(), self.arena);
        for (path, (class, aspect_ratio)) in image.paths.iter().zip(parts) {
            let svg = Svg {
                width: Value::Str("400em"),
                height,
                has_fixed_width: false,
                view_width: 400_000.0,
                view_height: image.height,
                aspect_ratio: Some(aspect_ratio),
                path: fixed_path(path),
            };
            let span = self.svg_span(&[class], svg, options);
            span.set_em("height", height);
            spans.push(span);
        }
        let node = if spans.len() == 1 {
            spans.pop().expect("there is one span")
        } else {
            Node::span(self.arena, &["katex-stretchy"], spans, Some(options))
        };
        node.height = height;
        node.set_em("height", height);
        node.set_em("min-width", image.min_width);
        node
    }
}
