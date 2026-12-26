//! CSS values, formatted like KaTeX does.

/// Value of a CSS property.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Em(f64),
    Str(&'a str),
}

impl Value<'_> {
    pub fn write(self, out: &mut String) {
        match self {
            Value::Em(x) => write_em(x, out),
            Value::Str(s) => write_escaped(s, out),
        }
    }
}

/// CSS properties, in the order they were first set.
pub type Style<'a> = bumpalo::collections::Vec<'a, (&'static str, Value<'a>)>;

/// Set a property, in place if it already has a value.
pub fn set<'a>(style: &mut Style<'a>, name: &'static str, value: Value<'a>) {
    match style.iter_mut().find(|property| property.0 == name) {
        Some(property) => property.1 = value,
        None => style.push((name, value)),
    }
}

pub fn write_property(name: &str, value: Value, out: &mut String) {
    out.push_str(name);
    out.push(':');
    value.write(out);
    out.push(';');
}

/// Write `x` in ems, like JavaScript's `+x.toFixed(4) + "em"`.
pub fn write_em(x: f64, out: &mut String) {
    write_rounded(x, out);
    out.push_str("em");
}

fn write_rounded(x: f64, out: &mut String) {
    let abs = x.abs();
    // The fast path needs exact integers.
    if abs.is_nan() || abs >= 1e9 {
        return write_large(x, out);
    }
    let scaled = abs * 1e4;
    let floor = scaled.floor();
    let fraction = scaled - floor;
    let rounded = if (fraction - 0.5).abs() > 1e-3 {
        floor as u64 + u64::from(fraction > 0.5)
    } else if is_tie(abs) {
        floor as u64 + 1
    } else {
        // `scaled` is itself rounded, so let the standard library decide.
        let digits = format!("{abs:.4}").replace('.', "");
        digits.parse().expect("only digits")
    };
    if rounded == 0 {
        return out.push('0');
    }
    if x < 0.0 {
        out.push('-');
    }
    let mut buffer = [0; 20];
    out.push_str(write_digits(rounded / 10_000, 1, &mut buffer));
    let decimals = rounded % 10_000;
    if decimals != 0 {
        out.push('.');
        out.push_str(write_digits(decimals, 4, &mut buffer).trim_end_matches('0'));
    }
}

/// Whether a number is halfway between two multiples of 1e-4.
/// It is then an odd multiple of 1/32, since no other multiple of 1/20000 is a float.
fn is_tie(x: f64) -> bool {
    let n = x * 32.0;
    n.fract() == 0.0 && n % 2.0 == 1.0
}

/// Write an integer with at least `min_len` digits.
fn write_digits(mut n: u64, min_len: usize, buffer: &mut [u8; 20]) -> &str {
    let mut start = buffer.len();
    while n > 0 || buffer.len() - start < min_len {
        start -= 1;
        buffer[start] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    std::str::from_utf8(&buffer[start..]).expect("only digits")
}

/// Write a number as JavaScript does, for those that are too large for `write_rounded`.
fn write_large(x: f64, out: &mut String) {
    if x.is_nan() {
        return out.push_str("NaN");
    }
    if x < 0.0 {
        out.push('-');
    }
    let x = x.abs();
    if x.is_infinite() {
        out.push_str("Infinity");
    } else if x < 1e21 {
        let rounded: f64 = format!("{x:.4}").parse().expect("a number");
        out.push_str(&rounded.to_string());
    } else {
        out.push_str(&format!("{x:e}").replace('e', "e+"));
    }
}

/// Write text with the characters that are special in HTML escaped.
pub fn write_escaped(text: &str, out: &mut String) {
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        let escaped = match b {
            b'&' => "&amp;",
            b'>' => "&gt;",
            b'<' => "&lt;",
            b'"' => "&quot;",
            b'\'' => "&#x27;",
            _ => continue,
        };
        out.push_str(&text[start..i]);
        out.push_str(escaped);
        start = i + 1;
    }
    out.push_str(&text[start..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn em(x: f64) -> String {
        let mut out = String::new();
        write_em(x, &mut out);
        out
    }

    /// Expected values come from Node.
    #[test]
    fn ems() {
        for (x, expected) in [
            (0.0, "0em"),
            (-0.0, "0em"),
            (-0.00001, "0em"),
            (1.0, "1em"),
            (-1.5, "-1.5em"),
            (0.2222222, "0.2222em"),
            (0.99996, "1em"),
            (10.0305, "10.0305em"),
            (0.0001, "0.0001em"),
            // Exact ties round away from zero.
            (0.03125, "0.0313em"),
            (-0.03125, "-0.0313em"),
            (0.09375, "0.0938em"),
            // These are just below or above a tie.
            (0.00005, "0.0001em"),
            (0.00015, "0.0001em"),
            (1.00005, "1.0001em"),
            (1.00015, "1.0002em"),
            (1234567890.12345, "1234567890.1235em"),
            (1e21, "1e+21em"),
            (-1.5e300, "-1.5e+300em"),
            (f64::INFINITY, "Infinityem"),
            (f64::NAN, "NaNem"),
        ] {
            assert_eq!(em(x), expected, "{x}");
        }
    }

    #[test]
    fn escapes() {
        let mut out = String::new();
        write_escaped("a<b> & \"\u{e9}'", &mut out);
        assert_eq!(out, "a&lt;b&gt; &amp; &quot;\u{e9}&#x27;");
    }
}
