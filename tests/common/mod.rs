//! Loading and rendering of cases, shared by the corpus test, the bench and the fuzzer.

use std::{
    collections::BTreeMap,
    fs, panic,
    path::{Path, PathBuf},
};

use katex_pure::{Options, Strict};
use serde::{Deserialize, de::DeserializeOwned};

pub struct Case {
    pub id: String,
    pub tex: String,
    pub options: Options,
}

#[derive(Deserialize)]
struct RawCase {
    id: String,
    tex: String,
    options: RawOptions,
}

/// KaTeX options as written in the corpus.
/// Unknown ones are rejected, so that none is silently ignored.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawOptions {
    display_mode: Option<bool>,
    throw_on_error: Option<bool>,
    error_color: Option<String>,
    #[serde(default)]
    macros: BTreeMap<String, String>,
    color_is_text_color: Option<bool>,
    strict: Option<RawStrict>,
    trust: Option<bool>,
    max_size: Option<f64>,
    max_expand: Option<usize>,
    /// Used by one spec, but KaTeX has no such option.
    #[serde(rename = "unicodeTextInMathMode")]
    _unicode_text_in_math_mode: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawStrict {
    Bool(bool),
    Name(StrictName),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum StrictName {
    Ignore,
    Warn,
    Error,
}

impl From<RawCase> for Case {
    fn from(raw: RawCase) -> Self {
        Case {
            id: raw.id,
            tex: raw.tex,
            options: raw.options.into(),
        }
    }
}

impl From<RawOptions> for Options {
    fn from(raw: RawOptions) -> Self {
        let default = Options::default();
        Options {
            display_mode: raw.display_mode.unwrap_or(default.display_mode),
            throw_on_error: raw.throw_on_error.unwrap_or(default.throw_on_error),
            error_color: raw.error_color.unwrap_or(default.error_color),
            macros: raw.macros.into_iter().collect(),
            color_is_text_color: raw
                .color_is_text_color
                .unwrap_or(default.color_is_text_color),
            strict: match raw.strict {
                None => default.strict,
                Some(RawStrict::Bool(false) | RawStrict::Name(StrictName::Ignore)) => {
                    Strict::Ignore
                }
                Some(RawStrict::Name(StrictName::Warn)) => Strict::Warn,
                Some(RawStrict::Bool(true) | RawStrict::Name(StrictName::Error)) => Strict::Error,
            },
            trust: raw.trust.unwrap_or(default.trust),
            max_size: raw.max_size.unwrap_or(default.max_size),
            max_expand: raw.max_expand.unwrap_or(default.max_expand),
        }
    }
}

pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Names of the corpus files, without extension, sorted.
pub fn corpus_names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root().join("corpus"))
        .expect("cannot read corpus/")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

pub fn load_cases(name: &str) -> Vec<Case> {
    let path = root().join("corpus").join(format!("{name}.jsonl"));
    read_jsonl::<RawCase>(&path)
        .into_iter()
        .map(Case::from)
        .collect()
}

pub fn parse_case(json: &str) -> serde_json::Result<Case> {
    serde_json::from_str::<RawCase>(json).map(Case::from)
}

/// Render a case, in the format of the oracle.
pub fn render(case: &Case) -> (&'static str, String) {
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

pub fn read_jsonl<T: DeserializeOwned>(path: &PathBuf) -> Vec<T> {
    let text =
        fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("{}:{}: {e}", path.display(), i + 1))
        })
        .collect()
}
