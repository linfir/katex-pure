# katex-pure

An unofficial port of [KaTeX](https://katex.org) to pure Rust, for rendering math on the server.
It turns TeX into HTML without JavaScript, and its only dependency is `bumpalo`.

The output is meant to be the same as KaTeX 0.19.4, byte for byte.
It is compared with the real KaTeX on more than 33,000 formulas, and on random ones.

Most of the port was written by [Claude](https://claude.com/claude-code).

## Usage

The crate is not on crates.io yet:

```toml
[dependencies]
katex-pure = { git = "https://github.com/linfir/katex-pure" }
```

```rust
use katex_pure::{Options, render_to_string};

# fn main() -> Result<(), katex_pure::ParseError> {
let options = Options {
    display_mode: true,
    macros: vec![("\\R".to_owned(), "\\mathbb{R}".to_owned())],
    ..Options::default()
};
let html = render_to_string("\\forall x \\in \\R, \\quad x^2 \\ge 0", &options)?;
assert!(html.starts_with("<span class=\"katex-display\">"));
# Ok(())
# }
```

Pages also need the style sheet and the fonts of KaTeX.
They are embedded in the `assets` module, as files to serve or to write next to your pages.
Turn off the default `assets` feature to leave them out, about 280 KB.
Then take them from the [0.19.4 release][release], since other versions may use different class names.

[release]: https://github.com/KaTeX/KaTeX/releases/tag/v0.19.4

## Errors

By default, invalid input returns a `ParseError`, whose message is the one of KaTeX:

```rust
use katex_pure::{Options, render_to_string};

let error = render_to_string("\\frac{1", &Options::default()).unwrap_err();
assert!(error.to_string().starts_with("KaTeX parse error: "));
```

With `throw_on_error: false`, the result is instead the input in red, with the message as a tooltip.

## Options

These work as in KaTeX, with the same defaults:

| Option | Default | Effect |
|---|---|---|
| `display_mode` | `false` | Render as a displayed equation. |
| `throw_on_error` | `true` | Return errors rather than showing them in the output. |
| `error_color` | `"#cc0000"` | Color of errors and unsupported commands. |
| `macros` | none | Extra macros, with the backslash in their names. |
| `color_is_text_color` | `false` | Make `\color` take its content as an argument. |
| `strict` | `Strict::Warn` | Whether to reject input that LaTeX would not accept. Warnings are not reported. |
| `trust` | `false` | Allow links, images and HTML attributes. |
| `max_size` | infinite | Largest size that the input can ask for, in ems. |
| `max_expand` | `1000` | Largest number of macro expansions. |

## Differences with KaTeX

- Only HTML is produced, like `output: "html"`, and never MathML.
  KaTeX marks this HTML with `aria-hidden`, so screen readers skip it: provide another version of the formula if you need one.
- `leqno`, `fleqn`, `minRuleThickness` and `globalGroup` are not supported.
- `strict` and `trust` cannot be functions, and macros can only be strings.
- Macros defined in a formula are never kept for the next ones.
- Nesting is limited to 100 levels.
- `\message`, `\errmessage` and `\show` print nothing.
- The extensions of KaTeX, such as mhchem, are not included.

## Untrusted input

Text from the input is escaped in the output.
Keep `trust` off for input that you do not control: it allows any URL, including `javascript:` ones, and any inline style.
Set `max_size` too, or formulas can cover the rest of the page.

Deeply nested formulas need up to 1.2 MB of stack in release builds, and 1.6 MB in debug builds.
The threads of Rust have 2 MB by default, but be careful with smaller ones.

## Development

The recipes below need [just](https://just.systems) and Node, and download KaTeX when needed.

- `just oracle` renders the formulas of `corpus/` with KaTeX. Run it once before the tests.
- `just test` runs the tests and compares our output with the one of KaTeX.
- `just fuzz` does the same on random formulas.
- `just bench` times the corpus.
- `just data` generates the tables of `src/data/` from the sources of KaTeX.
- `just assets` copies the style sheet and the `woff2` fonts from its release.

## License

MIT, like KaTeX, from which the code and the data tables are derived.
See the `LICENSE` file for both copyright notices.

The fonts in `assets/fonts` are under the [SIL Open Font License 1.1](https://openfontlicense.org), with the notices in their metadata.
