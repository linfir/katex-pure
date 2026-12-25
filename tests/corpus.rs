//! Compare our output with KaTeX's on the whole corpus.
//! Fails if fewer cases pass than recorded in tests/pass-counts.json.
//!
//! DIFFS=n sets how many diffs to print per file.
//! CORPUS=name restricts the run to one file.
//! UPDATE=1 records the new counts.

mod common;

use std::{collections::BTreeMap, env, fs, panic};

use common::{Case, corpus_names, load_cases, read_jsonl, root};
use serde::{Deserialize, Serialize};

/// Warnings are not compared, since we do not emit any.
#[derive(Deserialize)]
struct Expected {
    html: Option<String>,
    error: Option<String>,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
struct Counts {
    html: usize,
    error: usize,
}

const DEFAULT_DIFFS: usize = 3;
/// Bytes shown before and after the first difference.
const CONTEXT: (usize, usize) = (60, 120);

#[test]
fn corpus() {
    let max_diffs = env::var("DIFFS").map_or(DEFAULT_DIFFS, |n| n.parse().expect("bad DIFFS"));
    let update = env::var_os("UPDATE").is_some();
    let mut names = corpus_names();
    if let Ok(only) = env::var("CORPUS") {
        names.retain(|name| *name == only);
        assert!(!names.is_empty(), "no corpus named {only}");
    }

    let counts_path = root().join("tests/pass-counts.json");
    let mut recorded: BTreeMap<String, Counts> = match fs::read_to_string(&counts_path) {
        Ok(text) => serde_json::from_str(&text).expect("bad pass-counts.json"),
        Err(_) if update => BTreeMap::new(),
        Err(e) => panic!("cannot read {}: {e}", counts_path.display()),
    };

    // Panics are reported as diffs.
    let hook = panic::take_hook();
    let mut regressions = Vec::new();
    for name in names {
        let cases = load_cases(&name);
        let expected = load_expected(&name, cases.len());
        panic::set_hook(Box::new(|_| {}));
        let passed = check(&name, &cases, &expected, max_diffs);
        let _ = panic::take_hook();

        let old = recorded.insert(name.clone(), passed).unwrap_or_default();
        for (kind, old, new) in [
            ("html", old.html, passed.html),
            ("error", old.error, passed.error),
        ] {
            if new < old {
                regressions.push(format!("{name} {kind}: {old} -> {new}"));
            }
        }
    }
    panic::set_hook(hook);

    if update {
        let text = serde_json::to_string_pretty(&recorded).unwrap() + "\n";
        fs::write(&counts_path, text).unwrap();
    } else {
        assert!(
            regressions.is_empty(),
            "fewer cases pass than recorded:\n{}",
            regressions.join("\n")
        );
    }
}

fn load_expected(name: &str, len: usize) -> Vec<Expected> {
    let path = root().join("expected").join(format!("{name}.jsonl"));
    assert!(
        path.exists(),
        "{} is missing, run `just oracle`",
        path.display()
    );
    let expected = read_jsonl::<Expected>(&path);
    assert_eq!(
        expected.len(),
        len,
        "{} does not match the corpus, run `just oracle`",
        path.display()
    );
    expected
}

fn check(name: &str, cases: &[Case], expected: &[Expected], max_diffs: usize) -> Counts {
    let mut passed = Counts::default();
    let mut total = Counts::default();
    let mut diffs = 0;
    for (i, (case, expected)) in cases.iter().zip(expected).enumerate() {
        let (want, total, passed) = match (&expected.html, &expected.error) {
            (Some(html), None) => (("html", html.as_str()), &mut total.html, &mut passed.html),
            (None, Some(error)) => (
                ("error", error.as_str()),
                &mut total.error,
                &mut passed.error,
            ),
            _ => panic!("{name}:{}: expected either html or error", i + 1),
        };
        *total += 1;
        let (kind, got) = render(case);
        if (kind, got.as_str()) == want {
            *passed += 1;
        } else if diffs < max_diffs {
            diffs += 1;
            println!("--- {name}:{} ({})", i + 1, case.id);
            println!("tex:  {:?}", case.tex);
            print_diff(want, (kind, &got));
        }
    }
    println!(
        "{name}: html {}/{} ({}), error {}/{} ({})",
        passed.html,
        total.html,
        percent(passed.html, total.html),
        passed.error,
        total.error,
        percent(passed.error, total.error),
    );
    passed
}

/// Render a case, in the format of the oracle.
fn render(case: &Case) -> (&'static str, String) {
    match panic::catch_unwind(|| katex_pure::render_to_string(&case.tex, &case.options)) {
        Ok(Ok(html)) => ("html", html),
        Ok(Err(e)) => ("error", format!("ParseError: {e}")),
        Err(payload) => {
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("unknown");
            ("panic", message.to_owned())
        }
    }
}

/// Print both strings around their first difference.
fn print_diff(want: (&str, &str), got: (&str, &str)) {
    let common = if want.0 == got.0 {
        let same = |(a, b): &(u8, u8)| a == b;
        want.1.bytes().zip(got.1.bytes()).take_while(same).count()
    } else {
        0
    };
    println!("want {}: {}", want.0, excerpt(want.1, common));
    println!("got  {}: {}", got.0, excerpt(got.1, common));
}

fn excerpt(s: &str, at: usize) -> String {
    let start = s.floor_char_boundary(at.saturating_sub(CONTEXT.0));
    let end = s.ceil_char_boundary((at + CONTEXT.1).min(s.len()));
    let before = if start > 0 { "..." } else { "" };
    let after = if end < s.len() { "..." } else { "" };
    format!("{before}{}{after}", &s[start..end])
}

/// Rounded down, so that 100% means that everything passes.
fn percent(n: usize, total: usize) -> String {
    if total == 0 {
        return "-".to_owned();
    }
    let tenths = n * 1000 / total;
    format!("{}.{}%", tenths / 10, tenths % 10)
}
