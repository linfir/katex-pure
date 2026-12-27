//! CSS values, formatted like KaTeX does.

use std::fmt::Write;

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
    let mut distance = fraction - 0.5;
    if distance.abs() < 1e-3 {
        // `scaled` is itself rounded, so add its exact error.
        distance += abs.mul_add(1e4, -scaled);
    }
    // Ties go away from zero.
    let rounded = floor as u64 + u64::from(distance >= 0.0);
    if rounded == 0 {
        return out.push('0');
    }
    if x < 0.0 {
        out.push('-');
    }
    let push_digit = |digit: u64, out: &mut String| out.push(char::from(b'0' + digit as u8));
    let (integer, mut decimals) = (rounded / 10_000, rounded % 10_000);
    if integer < 10 {
        push_digit(integer, out);
    } else {
        let _ = write!(out, "{integer}");
    }
    if decimals != 0 {
        out.push('.');
        let mut unit = 1000;
        while decimals != 0 {
            push_digit(decimals / unit, out);
            decimals %= unit;
            unit /= 10;
        }
    }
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

    /// The standard library rounds exactly, except that ties go to even.
    #[test]
    fn ems_near_ties() {
        for i in 0..200_000_u32 {
            let tie = (f64::from(i) + 0.5) / 1e4;
            for x in [tie.next_down(), tie, tie.next_up(), tie * 3.7] {
                let exact = format!("{x:.4}");
                let is_tie = (x * 32.0).fract() == 0.0;
                if !is_tie {
                    let expected: f64 = exact.parse().unwrap();
                    assert_eq!(em(x), format!("{expected}em"), "{x:e}");
                }
            }
        }
    }

    #[test]
    fn escapes() {
        let mut out = String::new();
        write_escaped("a<b> & \"\u{e9}'", &mut out);
        assert_eq!(out, "a&lt;b&gt; &amp; &quot;\u{e9}&#x27;");
    }
}
