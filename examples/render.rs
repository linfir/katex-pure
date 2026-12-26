//! Render cases from the standard input, for tools/fuzz.mjs.
//! Input lines are like those of corpus/, and output lines like those of expected/.

#[path = "../tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use std::io::{self, BufWriter, Write};

fn main() -> io::Result<()> {
    // Panics are part of the output.
    std::panic::set_hook(Box::new(|_| {}));
    let mut out = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lines() {
        let case = common::parse_case(&line?)?;
        let (kind, text) = common::render(&case);
        writeln!(out, "{}", serde_json::json!({ kind: text }))?;
    }
    out.flush()
}
