use super::*;
use crate::options::Strict;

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
    let pending = ["\\begin", "\\end"];
    for (name, spec) in data::functions() {
        // Names starting with two backslashes cannot be entered.
        if pending.contains(name) || (name.starts_with("\\\\") && name.len() > 2) {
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
            assert!(!error.contains("not implemented"), "{error}");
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
    ] {
        let input = open.repeat(10_000) + "x" + &close.repeat(10_000);
        let error = parse_in(&input, &Options::default(), Mode::Math).unwrap_err();
        assert!(error.contains("Too many nested groups"), "{error}");
    }
}
