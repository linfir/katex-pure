use crate::{Options, render_to_string};

/// Render and keep what is inside the outermost spans.
#[track_caller]
fn check(tex: &str, expected: &str) {
    let html = render_to_string(tex, &Options::default()).unwrap();
    let start = "<span class=\"katex\"><span class=\"katex-html\" aria-hidden=\"true\">";
    let inner = html
        .strip_prefix(start)
        .and_then(|html| html.strip_suffix("</span></span>"))
        .unwrap_or_else(|| panic!("{html}"));
    // Leave out the struts.
    let parts: String = inner
        .split("<span class=\"katex-base\">")
        .skip(1)
        .map(|base| {
            let (_, rest) = base.split_once("</span>").unwrap();
            format!("[{}]", rest.strip_suffix("</span>").unwrap())
        })
        .collect();
    assert_eq!(parts, expected, "{tex}");
}

/// Expected values come from KaTeX.
#[test]
fn spacing() {
    let glue = |size| format!("<span class=\"mspace\" style=\"margin-right:{size}em;\"></span>");
    let (bin, rel) = (&glue("0.2222"), &glue("0.2778"));
    check(
        "1+2=3",
        &format!(
            "[<span class=\"mord\">1</span>{bin}<span class=\"mbin\">+</span>{bin}]\
             [<span class=\"mord\">2</span>{rel}<span class=\"mrel\">=</span>{rel}]\
             [<span class=\"mord\">3</span>]"
        ),
    );
    // Without an operand, the operator is an ordinary atom.
    check(
        "-1",
        "[<span class=\"mord\">\u{2212}</span><span class=\"mord\">1</span>]",
    );
    // A color does not change the space.
    check(
        "\\textcolor{red}{1+}2",
        &format!(
            "[<span class=\"mord\" style=\"color:red;\">1</span>{bin}\
             <span class=\"mbin\" style=\"color:red;\">+</span>{bin}]\
             [<span class=\"mord\">2</span>]"
        ),
    );
}

#[test]
fn symbols_are_combined() {
    check("12", "[<span class=\"mord\">12</span>]");
    check(
        "\\text{ab c}",
        "[<span class=\"mord text\"><span class=\"mord\">ab\u{a0}c</span></span>]",
    );
    check(
        "\\text{\\tt--}",
        "[<span class=\"mord text\"><span class=\"mord\"><span class=\"mord mathtt\">--</span>\
         </span></span>]",
    );
}

#[test]
fn errors_are_shown() {
    let options = Options {
        throw_on_error: false,
        ..Options::default()
    };
    assert_eq!(
        render_to_string("{<", &options).unwrap(),
        "<span class=\"katex-error\" title=\"ParseError: KaTeX parse error: Expected &#x27;}&#x27;, \
         got &#x27;EOF&#x27; at end of input: {&lt;\" style=\"color:#cc0000\">{&lt;</span>"
    );
}

#[test]
fn deepest_nesting_fits_in_the_stack() {
    for (open, close) in [
        ("{", "}"),
        ("x^{", "}"),
        ("\\text{$", "$}"),
        ("\\frac{", "}2"),
        ("\\sqrt{", "}"),
        ("\\left(", "\\right)"),
        ("\\sum\\limits_{", "}"),
        ("\\operatorname{", "}"),
        ("\\smash[t]{", "}"),
        ("\\hat{", "}"),
        ("\\hat{x}^{", "}"),
        ("\\overbrace{", "}^2"),
        ("\\fbox{$", "$}"),
        ("\\xrightarrow{", "}"),
        ("\\begin{matrix}", "\\end{matrix}"),
    ] {
        // The deepest input that the parser accepts.
        let html = (1..200)
            .rev()
            .map(|depth| open.repeat(depth) + "x" + &close.repeat(depth))
            .find_map(|tex| render_to_string(&tex, &Options::default()).ok());
        assert!(html.is_some_and(|html| html.len() > 1000), "{open}");
    }
}

#[test]
fn punctuation_before_a_closing_delimiter() {
    let html = |tex| render_to_string(tex, &Options::default()).unwrap();
    let glue = "<span class=\"mpunct\">,</span>\
                <span class=\"mspace\" style=\"margin-right:0.1667em;\"></span>\
                <span class=\"mclose";
    assert!(html("\\left(a,\\right)").contains(glue));
    // Only the style around the delimiters matters.
    let count = |tex| html(tex).matches("mspace").count();
    assert_eq!(count("\\scriptstyle\\left(\\textstyle,\\right)"), 0);
    assert_eq!(count("\\left(\\scriptstyle,\\right)"), 1);
}

#[test]
fn middle_delimiters_grow_with_the_content() {
    let html = render_to_string(
        "\\left(\\rule{1em}{2em}\\middle/\\right)",
        &Options::default(),
    );
    let html = html.unwrap();
    let sizes: Vec<_> = html
        .split("delimsizing ")
        .skip(1)
        .map(|rest| &rest[..5])
        .collect();
    // The parentheses are stacks, which slashes cannot be.
    assert_eq!(sizes, ["mult\"", "size4", "mult\""]);
}

#[test]
fn unknown_delimiters_are_errors() {
    let error = render_to_string("\\left\\surd x\\right)", &Options::default());
    assert!(error.is_err());
}

#[test]
fn accents_do_not_move_scripts() {
    let sup = |tex| {
        let html = render_to_string(tex, &Options::default()).unwrap();
        let (_, scripts) = html.split_once("msupsub").unwrap();
        scripts.to_owned()
    };
    assert_eq!(sup("\\hat{x}^2"), sup("x^2"));
    assert_ne!(sup("\\hat{xy}^2"), sup("xy^2"));
}

#[test]
fn separators_after_the_last_column() {
    let html = render_to_string("\\begin{array}{|c||}a\\end{array}", &Options::default()).unwrap();
    assert_eq!(html.matches("vertical-separator").count(), 3);
}
