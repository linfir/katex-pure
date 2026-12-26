use super::*;
use crate::{
    options::Strict,
    parse_node::{LeftRight, RowTag},
};

/// Write nodes in a compact form, for comparisons.
fn show(nodes: Nodes) -> String {
    nodes.iter().map(show_node).collect()
}

fn show_node(node: &ParseNode) -> String {
    let script = |mark, node: &Option<&ParseNode>| match node {
        Some(node) => format!("{mark}{}", show_node(node)),
        None => String::new(),
    };
    match node {
        ParseNode::Symbol(symbol) => symbol.text.to_owned(),
        ParseNode::OrdGroup(group) => format!("{{{}}}", show(group.body)),
        ParseNode::SupSub { base, sup, sub } => {
            let base = script("", base);
            format!("[{base}{}{}]", script("_", sub), script("^", sup))
        }
        ParseNode::Accent(accent) => format!("{}({})", accent.label, show_node(&accent.base)),
        ParseNode::Verb { body, star } => format!("verb{}({body})", if *star { "*" } else { "" }),
        other => format!("{other:?}"),
    }
}

fn parse_in(input: &str, options: &Options, mode: Mode) -> Result<String, String> {
    let arena = Bump::new();
    let mut parser = Parser::new(&arena, input, options);
    parser.gullet.mode = mode;
    parser.parse().map(show).map_err(|e| e.to_string())
}

#[track_caller]
fn check(input: &str, expected: &str) {
    let result = parse_in(input, &Options::default(), Mode::Math);
    assert_eq!(result.as_deref(), Ok(expected));
}

#[track_caller]
fn check_text(input: &str, expected: &str) {
    let result = parse_in(input, &Options::default(), Mode::Text);
    assert_eq!(result.as_deref(), Ok(expected));
}

#[track_caller]
fn check_error(input: &str, options: &Options, expected: &str) {
    let result = parse_in(input, options, Mode::Math);
    assert_eq!(result, Err(format!("KaTeX parse error: {expected}")));
}

#[test]
fn groups() {
    check("a {b c}\\begingroup d\\endgroup", "a{bc}{d}");
    check("\\def\\a{x}{\\def\\a{y}\\a}\\a", "{y}x");
    check("\\relax", "");
}

#[test]
fn scripts() {
    check("x^2_{ij}", "[x_{ij}^2]");
    check("x_1 ^ \\relax 2", "[x_1^2]");
    check("^2", "[^2]");
    check("x''", "[x^{\\prime\\prime}]");
    check("x'^2_1", "[x_1^{\\prime2}]");
    check("x\u{b2}\u{207f}\u{2081}y", "[x_{1}^{2n}]y");
}

#[test]
fn characters() {
    check("\\hbar\\verb*|a b|", "\\hbarverb*(a b)");
    check("\u{e9}", "\\acute(e)");
    check("i\u{301}\u{308}", "\\ddot(\\acute(\u{131}))");
    check("\u{4e2d}", "\u{4e2d}");
    check_text("\u{e9}", "\\'(e)");
    check_text("a---b--c-d ''e```", "a---b--c-d ''e```");
}

#[test]
fn ligatures() {
    let arena = Bump::new();
    let options = Options::default();
    let mut parser = Parser::new(&arena, "-----'''", &options);
    parser.gullet.mode = Mode::Text;
    let texts: Vec<_> = parser.parse().unwrap().iter().map(show_node).collect();
    assert_eq!(texts, ["---", "--", "''", "'"]);
}

#[test]
fn errors() {
    let options = Options::default();
    check_error(
        "1^2'",
        &options,
        "Double superscript at position 4: 1^2'\u{332}",
    );
    check_error(
        "{1^}",
        &options,
        "Expected group after '^' at position 3: {1^\u{332}}",
    );
    check_error(
        "{1",
        &options,
        "Expected '}', got 'EOF' at end of input: {1",
    );
    check_error(
        "\\relax\\limits",
        &options,
        "Limit controls must follow a math operator at position 7: \
         \\relax\\\u{332}l\u{332}i\u{332}m\u{332}i\u{332}t\u{332}s\u{332}",
    );
    let options = Options {
        strict: Strict::Error,
        ..options
    };
    check_error(
        "\u{1f600}",
        &options,
        "LaTeX-incompatible input and strict mode is set to 'error': \
         Unrecognized Unicode character \"\u{fffd}\" (55357) [unknownSymbol] \
         at position 1: \u{fffd}\u{332}\u{fffd}\u{332}",
    );
}

#[test]
fn undefined_commands_are_shown() {
    let options = Options {
        throw_on_error: false,
        ..Options::default()
    };
    let arena = Bump::new();
    let nodes = parse(&arena, "\\xy", &options).unwrap();
    let [ParseNode::Color { color, body }] = nodes else {
        panic!("{nodes:?}");
    };
    assert_eq!(*color, options.error_color);
    let [ParseNode::Text { body, font: None }] = body else {
        panic!("{body:?}");
    };
    assert_eq!(show(body), "\\xy");
}

#[test]
fn nesting_is_limited() {
    let nested = |depth| "{".repeat(depth) + &"}".repeat(depth);
    let expected = nested(MAX_NESTING);
    check(&expected, &expected);
    let error = parse_in(&nested(100_000), &Options::default(), Mode::Math).unwrap_err();
    assert!(error.contains("Too many nested groups"), "{error}");
}

/// Parse with `trust`, and return the only node.
#[track_caller]
fn with_node(input: &str, check: impl FnOnce(&ParseNode)) {
    let arena = Bump::new();
    let options = Options {
        trust: true,
        ..Options::default()
    };
    let nodes = parse(&arena, input, &options).unwrap();
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    check(&nodes[0]);
}

#[test]
fn all_functions_have_a_handler() {
    for (name, spec) in data::functions() {
        // Names starting with two backslashes cannot be entered.
        if name.starts_with("\\\\") && name.len() > 2 {
            continue;
        }
        let mut input = format!("{name} ");
        for i in spec.num_optional_args..spec.num_optional_args + spec.num_args {
            input += match spec.arg_types.get(i) {
                Some(data::ArgType::Color) => "{red}",
                Some(data::ArgType::Size) => "{1em}",
                _ => "{1}",
            };
        }
        let mode = if spec.allowed_in_math {
            Mode::Math
        } else {
            Mode::Text
        };
        if let Err(error) = parse_in(&input, &Options::default(), mode) {
            assert!(!error.contains("No function handler"), "{error}");
        }
    }
}

#[test]
fn fractions() {
    for input in [
        "a\\above1pt b",
        "\\frac{a}{b}",
        "a \\over b",
        "\\genfrac(]{0pt}{}ab",
    ] {
        with_node(input, |node| {
            let ParseNode::GenFrac(fraction) = node else {
                panic!("{node:?}");
            };
            assert_eq!(show_node(&fraction.numer), "{a}");
            assert_eq!(show_node(&fraction.denom), "{b}");
            assert_eq!(fraction.has_bar_line, !input.contains("genfrac"));
        });
    }
}

#[test]
fn delimiters() {
    with_node("\\left( \\color{red} a \\middle| b \\right]", |node| {
        let ParseNode::LeftRight(node) = node else {
            panic!("{node:?}");
        };
        assert_eq!((node.left, node.right), ("(", "]"));
        assert_eq!(node.right_color, Some("red"));
    });
    let options = Options::default();
    check_error(
        "\\middle|",
        &options,
        "\\middle without preceding \\left at position 8: \\middle|\u{332}",
    );
    check_error(
        "\\big{ab}",
        &options,
        "Invalid delimiter type 'ordgroup' at position 5: \
         \\big{\u{332}a\u{332}b\u{332}}\u{332}",
    );
}

#[test]
fn links() {
    let is_trusted = |url: &str| {
        let mut result = false;
        with_node(&format!("\\url{{{url}}}"), |node| {
            result = matches!(node, ParseNode::Href { .. });
        });
        result
    };
    for url in ["a/b:c", "HTTP://a", "", "#a", "a&b", "x-y+z.1:"] {
        assert!(is_trusted(url), "{url:?}");
    }
    for url in ["1a:b", ":", "javascript&colon;a", "a&#0058;b", "a&#X03A;b"] {
        assert!(!is_trusted(url), "{url:?}");
    }
}

#[test]
fn html_data() {
    with_node("\\htmlData{a=1, b =2{,}3=4,a=5}{x}", |node| {
        let ParseNode::Html { attributes, .. } = node else {
            panic!("{node:?}");
        };
        assert_eq!(*attributes, [("data-a", "5"), ("data-b", "2,3=4")]);
    });
    let error = "\\htmlData key/value 'b' missing equals sign";
    check_error("\\htmlData{a=1,b}{x}", &Options::default(), error);
}

#[test]
fn images() {
    with_node(
        "\\includegraphics[width=2em, height=3]{a/b.c.png}",
        |node| {
            let ParseNode::IncludeGraphics(image) = node else {
                panic!("{node:?}");
            };
            assert_eq!(image.alt, "b.c");
            assert_eq!(image.width.unit.name(), "em");
            assert_eq!((image.height.number, image.height.unit.name()), (3.0, "bp"));
        },
    );
}

#[test]
fn deep_functions_do_not_overflow_the_stack() {
    for (open, close) in [
        ("\\left(", "\\right)"),
        ("\\sqrt{", "}"),
        ("\\text{$", "$}"),
        ("x^{\\frac{", "}2}"),
        ("\\color{red}", ""),
        ("\\begin{matrix}", "\\end{matrix}"),
    ] {
        let input = open.repeat(10_000) + "x" + &close.repeat(10_000);
        let error = parse_in(&input, &Options::default(), Mode::Math).unwrap_err();
        assert!(error.contains("Too many nested groups"), "{error}");
    }
}

/// Parse in display mode, and describe the array that is the only node.
fn show_array(input: &str) -> String {
    let arena = Bump::new();
    let options = Options {
        display_mode: true,
        ..Options::default()
    };
    let nodes = match parse(&arena, input, &options) {
        Ok(nodes) => nodes,
        Err(e) => return e.to_string(),
    };
    let array = match nodes {
        [ParseNode::Array(array)] => array,
        [
            ParseNode::LeftRight(LeftRight {
                body: [ParseNode::Array(array)],
                ..
            }),
        ] => array,
        _ => panic!("{nodes:?}"),
    };
    let show_cell = |cell: &ParseNode| match cell {
        ParseNode::Styling { body, .. } => show(body),
        _ => panic!("{cell:?}"),
    };
    let rows: Vec<String> = array
        .rows
        .iter()
        .map(|row| row.iter().map(show_cell).collect::<Vec<_>>().join("&"))
        .collect();
    let tags: String = array
        .tags
        .unwrap_or_default()
        .iter()
        .map(|tag| match tag {
            RowTag::None => '-',
            RowTag::Auto => 'a',
            RowTag::Manual(_) => 'm',
        })
        .collect();
    assert_eq!(array.lines_before_row.len(), array.rows.len().max(1) + 1);
    let lines: Vec<usize> = array.lines_before_row.iter().map(|l| l.len()).collect();
    let columns = array.columns.map_or(0, |columns| columns.len());
    format!(
        "{} tags:{tags} lines:{lines:?} columns:{columns}",
        rows.join("/")
    )
}

#[test]
fn arrays() {
    for (input, expected) in [
        (
            "\\begin{array}{l|c}\\hline a&b\\\\[1em] c\\\\\\hline\\hdashline\\end{array}",
            "{a}&{b}/{c} tags: lines:[1, 0, 2] columns:3",
        ),
        (
            "\\begin{pmatrix*}[r]a&b\\cr c\\end{pmatrix*}",
            "{a}&{b}/{c} tags: lines:[0, 0, 0] columns:2",
        ),
        (
            "\\begin{align}a&=b\\\\c\\nonumber\\\\d\\tag{x}\\end{align}",
            "{a}&{{}=b}/{c}/{d} tags:a-m lines:[0, 0, 0, 0] columns:2",
        ),
        (
            "\\begin{align*}a&b&c\\\\\\end{align*}",
            "{a}&{{}b}&{c} tags:-- lines:[0, 0] columns:3",
        ),
        (
            "\\begin{gather}\\end{gather}",
            "{} tags:a lines:[0, 0] columns:1",
        ),
    ] {
        assert_eq!(show_array(input), expected, "{input}");
    }
}

#[test]
fn alignat_checks_columns() {
    let array = |n, body| show_array(&format!("\\begin{{alignat}}{{{n}}}{body}\\end{{alignat}}"));
    let expected = "{a}&{{}b}&{c}&{{}d} tags:a lines:[0, 0] columns:4";
    assert_eq!(array("2", "a&b&c&d"), expected);
    assert_eq!(array("99999999999999999999999", "a&b&c&d"), expected);
    assert_eq!(
        array("1", "a&b&c"),
        "KaTeX parse error: Too many math in a row: expected 1, but got 1.5"
    );
}

#[test]
fn commutative_diagrams() {
    let arena = Bump::new();
    let options = Options {
        display_mode: true,
        ..Options::default()
    };
    let input = "\\begin{CD}A @>f>g> B\\\\@VVV @AAhA\\\\C @= D\\end{CD}";
    let nodes = parse(&arena, input, &options).unwrap();
    let [ParseNode::Array(array)] = nodes else {
        panic!("{nodes:?}");
    };
    let lengths: Vec<usize> = array.rows.iter().map(|row| row.len()).collect();
    assert_eq!(lengths, [3, 3, 3, 0]);
    // An odd row without arrows is empty.
    let nodes = parse(&arena, "\\begin{CD}A\\\\B\\end{CD}", &options).unwrap();
    assert!(matches!(nodes, [ParseNode::Array(array)] if array.rows[1].is_empty()));
    let error = show_array("\\begin{CD}A @>f> B\\end{CD}");
    assert!(error.contains("Missing a > character"), "{error}");
    let error = show_array("\\begin{CD}A @\\end{CD}");
    assert!(error.contains("Expected one of"), "{error}");
}
