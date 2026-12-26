//! SVG images, from KaTeX's `svgGeometry.ts`.

use std::fmt::Write;

use bumpalo::{Bump, collections::String as BumpString};

use super::{
    Builder,
    css::{Value, write_em},
    node::{Kind, Node, NodeRef},
    options::Options,
};
use crate::data;

/// An image with a single path.
#[derive(Clone, Copy, Debug)]
pub struct Svg<'a> {
    pub width: Value<'a>,
    pub height: f64,
    /// Override the CSS rule that makes images as wide as their parent.
    pub has_fixed_width: bool,
    pub view_width: f64,
    pub view_height: f64,
    pub aspect_ratio: Option<&'static str>,
    pub path: &'a str,
}

impl Svg<'_> {
    pub fn write(&self, out: &mut String) {
        out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"");
        self.width.write(out);
        out.push_str("\" height=\"");
        write_em(self.height, out);
        if self.has_fixed_width {
            // Without a semicolon at the end, unlike other styles.
            out.push_str("\" style=\"width:");
            self.width.write(out);
        }
        let _ = write!(
            out,
            "\" viewBox=\"0 0 {} {}",
            self.view_width, self.view_height
        );
        if let Some(aspect_ratio) = self.aspect_ratio {
            out.push_str("\" preserveAspectRatio=\"");
            out.push_str(aspect_ratio);
        }
        out.push_str("\"><path d=\"");
        out.push_str(self.path);
        out.push_str("\"/></svg>");
    }
}

impl<'a> Builder<'a> {
    /// A span with an image, whose size must then be set.
    pub fn svg_span(
        &self,
        classes: &[&'a str],
        svg: Svg<'a>,
        options: &Options<'a>,
    ) -> NodeRef<'a> {
        let svg = Node::new(self.arena, Kind::Svg(self.arena.alloc(svg)), &[]);
        self.wrap(classes, svg, Some(options))
    }

    /// The oval over `\oiint` and `\oiiint`, which are not in the fonts.
    pub fn integral_oval(
        &self,
        is_triple: bool,
        is_large: bool,
        options: &Options<'a>,
    ) -> NodeRef<'a> {
        let (name, width, height) = match (is_triple, is_large) {
            (false, false) => ("oiintSize1", 0.957, 0.499),
            (false, true) => ("oiintSize2", 1.472, 0.659),
            (true, false) => ("oiiintSize1", 1.304, 0.499),
            (true, true) => ("oiiintSize2", 1.98, 0.659),
        };
        self.static_svg(name, width, height, options)
    }

    /// An image that does not stretch, to put over something else.
    pub fn static_svg(
        &self,
        name: &str,
        width: f64,
        height: f64,
        options: &Options<'a>,
    ) -> NodeRef<'a> {
        let svg = Svg {
            width: Value::Em(width),
            height,
            has_fixed_width: true,
            view_width: 1000.0 * width,
            view_height: 1000.0 * height,
            aspect_ratio: Some("xMinYMin"),
            path: fixed_path(name),
        };
        let span = self.svg_span(&["katex-overlay"], svg, options);
        span.height = height;
        span.set_em("height", height);
        span.set_em("width", width);
        span
    }
}

pub fn fixed_path(name: &str) -> &'static str {
    data::svg_path(name).expect("the path is in the table")
}

/// The straight part of a tall delimiter, which is a piece that fonts repeat.
/// Each line is drawn twice, to look as dark as the font.
pub fn inner_path(arena: &Bump, piece: char, height: i64) -> &str {
    let lines: &[(u32, u32)] = match piece {
        '\u{239c}' => &[(291, 417)],
        '\u{2223}' => &[(145, 188)],
        '\u{2225}' => &[(145, 188), (367, 410)],
        '\u{239f}' => &[(457, 583)],
        '\u{23a2}' => &[(319, 403)],
        '\u{23a5}' => &[(263, 347)],
        '\u{23aa}' => &[(384, 504)],
        '\u{23d0}' => &[(312, 355)],
        '\u{2016}' => &[(257, 300), (478, 521)],
        _ => unreachable!("unknown piece {piece}"),
    };
    let mut path = BumpString::new_in(arena);
    for (left, right) in lines {
        let _ = write!(
            path,
            "M{left} 0 H{right} V{height} H{left}z M{left} 0 H{right} V{height} H{left}z"
        );
    }
    path.into_bump_str()
}

/// A square root of any height, in a view box of the given height.
pub fn sqrt_path(arena: &Bump, view_height: f64) -> &str {
    let segment = view_height - 54.0 - 80.0;
    let mut path = BumpString::new_in(arena);
    let _ = write!(
        path,
        "M702 80H40000040\n\
         H742v{segment}l-4 4-4 4c-.667.7 -2 1.5-4 2.5s-4.167 1.833-6.5 2.5-5.5 1-9.5 1\n\
         h-12l-28-84c-16.667-52-96.667 -294.333-240-727l-212 -643 -85 170\n\
         c-4-3.333-8.333-7.667-13 -13l-13-13l77-155 77-156c66 199.333 139 419.667\n\
         219 661 l218 661zM702 80H400000v40H742z"
    );
    path.into_bump_str()
}

/// The angle of `\phase`, in a view box of the given height.
pub fn phase_path(arena: &Bump, height: f64) -> &str {
    let mut path = BumpString::new_in(arena);
    let _ = write!(
        path,
        "M400000 {height} H0 L{} 0 l65 45 L145 {} H400000z",
        height / 2.0,
        height - 80.0
    );
    path.into_bump_str()
}

/// Delimiters drawn as a single path when they are tall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TallDelim {
    LeftBracket,
    RightBracket,
    Vert,
    DoubleVert,
    LeftFloor,
    RightFloor,
    LeftCeil,
    RightCeil,
    LeftParen,
    RightParen,
}

/// Path of a delimiter whose straight part has the given height.
pub fn tall_delim_path(arena: &Bump, delim: TallDelim, height: i64) -> &str {
    let mut path = BumpString::new_in(arena);
    let _ = match delim {
        TallDelim::LeftBracket => {
            write!(
                path,
                "M403 1759 V84 H666 V0 H319 V1759 v{height} v1759 v84 h347 v-84\n\
             H403z M403 1759 V0 H319 V1759 v{height} v1759 v84 h84z"
            )
        }
        TallDelim::RightBracket => {
            write!(
                path,
                "M347 1759 V0 H0 V84 H263 V1759 v{height} v1759 H0 v84 H347z\n\
             M347 1759 V0 H263 V1759 v{height} v1759 h84z"
            )
        }
        TallDelim::Vert => {
            let minus = -height;
            write!(
                path,
                "M145 15 v585 v{height} v585 c2.667,10,9.667,15,21,15\n\
             c10,0,16.667,-5,20,-15 v-585 v{minus} v-585 c-2.667,-10,-9.667,-15,-21,-15\n\
             c-10,0,-16.667,5,-20,15z M188 15 H145 v585 v{height} v585 h43z"
            )
        }
        TallDelim::DoubleVert => {
            let minus = -height;
            write!(
                path,
                "M145 15 v585 v{height} v585 c2.667,10,9.667,15,21,15\n\
             c10,0,16.667,-5,20,-15 v-585 v{minus} v-585 c-2.667,-10,-9.667,-15,-21,-15\n\
             c-10,0,-16.667,5,-20,15z M188 15 H145 v585 v{height} v585 h43z\n\
             M367 15 v585 v{height} v585 c2.667,10,9.667,15,21,15\n\
             c10,0,16.667,-5,20,-15 v-585 v{minus} v-585 c-2.667,-10,-9.667,-15,-21,-15\n\
             c-10,0,-16.667,5,-20,15z M410 15 H367 v585 v{height} v585 h43z"
            )
        }
        TallDelim::LeftFloor => {
            write!(
                path,
                "M319 602 V0 H403 V602 v{height} v1715 h263 v84 H319z\n\
             MM319 602 V0 H403 V602 v{height} v1715 H319z"
            )
        }
        TallDelim::RightFloor => {
            write!(
                path,
                "M319 602 V0 H403 V602 v{height} v1799 H0 v-84 H319z\n\
             MM319 602 V0 H403 V602 v{height} v1715 H319z"
            )
        }
        TallDelim::LeftCeil => {
            write!(
                path,
                "M403 1759 V84 H666 V0 H319 V1759 v{height} v602 h84z\n\
             M403 1759 V0 H319 V1759 v{height} v602 h84z"
            )
        }
        TallDelim::RightCeil => {
            write!(
                path,
                "M347 1759 V0 H0 V84 H263 V1759 v{height} v602 h84z\n\
             M347 1759 V0 h-84 V1759 v{height} v602 h84z"
            )
        }
        TallDelim::LeftParen => {
            let plus_84 = height + 84;
            let plus_92 = height + 92;
            write!(
                path,
                "M863,9c0,-2,-2,-5,-6,-9c0,0,-17,0,-17,0c-12.7,0,-19.3,0.3,-20,1\n\
             c-5.3,5.3,-10.3,11,-15,17c-242.7,294.7,-395.3,682,-458,1162c-21.3,163.3,-33.3,349,\n\
             -36,557 l0,{plus_84}c0.2,6,0,26,0,60c2,159.3,10,310.7,24,454c53.3,528,210,\n\
             949.7,470,1265c4.7,6,9.7,11.7,15,17c0.7,0.7,7,1,19,1c0,0,18,0,18,0c4,-4,6,-7,6,-9\n\
             c0,-2.7,-3.3,-8.7,-10,-18c-135.3,-192.7,-235.5,-414.3,-300.5,-665c-65,-250.7,-102.5,\n\
             -544.7,-112.5,-882c-2,-104,-3,-167,-3,-189\n\
             l0,-{plus_92}c0,-162.7,5.7,-314,17,-454c20.7,-272,63.7,-513,129,-723c65.3,\n\
             -210,155.3,-396.3,270,-559c6.7,-9.3,10,-15.3,10,-18z"
            )
        }
        TallDelim::RightParen => {
            let plus_144 = height + 144;
            let plus_9 = height + 9;
            write!(
                path,
                "M76,0c-16.7,0,-25,3,-25,9c0,2,2,6.3,6,13c21.3,28.7,42.3,60.3,\n\
             63,95c96.7,156.7,172.8,332.5,228.5,527.5c55.7,195,92.8,416.5,111.5,664.5\n\
             c11.3,139.3,17,290.7,17,454c0,28,1.7,43,3.3,45l0,{plus_9}\n\
             c-3,4,-3.3,16.7,-3.3,38c0,162,-5.7,313.7,-17,455c-18.7,248,-55.8,469.3,-111.5,664\n\
             c-55.7,194.7,-131.8,370.3,-228.5,527c-20.7,34.7,-41.7,66.3,-63,95c-2,3.3,-4,7,-6,11\n\
             c0,7.3,5.7,11,17,11c0,0,11,0,11,0c9.3,0,14.3,-0.3,15,-1c5.3,-5.3,10.3,-11,15,-17\n\
             c242.7,-294.7,395.3,-681.7,458,-1161c21.3,-164.7,33.3,-350.7,36,-558\n\
             l0,-{plus_144}c-2,-159.3,-10,-310.7,-24,-454c-53.3,-528,-210,-949.7,\n\
             -470,-1265c-4.7,-6,-9.7,-11.7,-15,-17c-0.7,-0.7,-6.7,-1,-18,-1z"
            )
        }
    };
    path.into_bump_str()
}
