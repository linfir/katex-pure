//! Time the corpus the way tools/render-oracle.mjs times KaTeX: one warm-up pass, then one timed.

#[path = "../tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use std::{hint::black_box, time::Instant};

use common::{Case, corpus_names, load_cases};

fn render_all(cases: &[Case]) -> usize {
    cases
        .iter()
        .filter(|case| black_box(katex_pure::render_to_string(&case.tex, &case.options)).is_err())
        .count()
}

fn main() {
    for name in corpus_names() {
        let cases = load_cases(&name);
        render_all(&cases);
        let start = Instant::now();
        let errors = render_all(&cases);
        let us = start.elapsed().as_secs_f64() * 1e6;
        println!(
            "{name}: {} cases, {errors} errors, {:.0} ms ({:.1} us/case)",
            cases.len(),
            us / 1e3,
            us / cases.len() as f64
        );
    }
}
