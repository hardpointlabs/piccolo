//! Implementation of `string.format`, following PUC-Rio Lua 5.4 where the two versions agree.
//!
//! Supported conversions: `%d %i %u %o %x %X %c %e %E %f %F %g %G %s %q %%`, with the `-`, `+`,
//! ` `, `#` and `0` flags, a width of up to two digits, and an optional precision.

use std::string::String as StdString;

use crate::Value;

/// Format `fmt` with `args`, where `args[0]` is the first argument after the format string.
///
/// Errors are returned as messages, in the same wording PUC-Rio Lua uses.
pub fn format(fmt: &[u8], args: &[Value<'_>]) -> Result<Vec<u8>, StdString> {
    let mut out = Vec::with_capacity(fmt.len());
    let mut next_arg = 0;
    let mut i = 0;

    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != b'%' {
            out.push(c);
            continue;
        }

        if fmt.get(i) == Some(&b'%') {
            out.push(b'%');
            i += 1;
            continue;
        }

        let mut spec = Spec::default();
        while let Some(&flag) = fmt.get(i) {
            match flag {
                b'-' => spec.left = true,
                b'+' => spec.plus = true,
                b' ' => spec.space = true,
                b'#' => spec.alt = true,
                b'0' => spec.zero = true,
                _ => break,
            }
            i += 1;
        }

        spec.width = parse_count(fmt, &mut i)?.unwrap_or(0);
        if fmt.get(i) == Some(&b'.') {
            i += 1;
            spec.precision = Some(parse_count(fmt, &mut i)?.unwrap_or(0));
        }

        let conv = *fmt
            .get(i)
            .ok_or_else(|| "invalid conversion to 'format'".to_owned())?;
        i += 1;

        let arg_number = next_arg + 2;
        let mut take = || {
            let v = args.get(next_arg).copied();
            next_arg += 1;
            v.ok_or_else(|| format!("bad argument #{arg_number} to 'format' (no value)"))
        };

        match conv {
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => {
                let v = take()?;
                let n = int_arg(v, arg_number)?;
                format_int(&mut out, &spec, conv, n);
            }
            b'c' => {
                let v = take()?;
                let n = int_arg(v, arg_number)?;
                pad(&mut out, &spec, b"", &[n as u8], false);
            }
            b'e' | b'E' | b'f' | b'F' | b'g' | b'G' => {
                let v = take()?;
                let n = num_arg(v, arg_number)?;
                format_float(&mut out, &spec, conv, n);
            }
            b's' => {
                let v = take()?;
                let bytes = match v {
                    Value::String(s) => s.as_bytes().to_vec(),
                    v => v.display().to_string().into_bytes(),
                };
                let bytes = match spec.precision {
                    Some(p) if p < bytes.len() => &bytes[..p],
                    _ => &bytes[..],
                };
                pad(&mut out, &spec, b"", bytes, false);
            }
            b'q' => {
                let v = take()?;
                quote(&mut out, v, arg_number)?;
            }
            other => {
                return Err(format!(
                    "invalid option '%{}' to 'format'",
                    char::from(other)
                ))
            }
        }
    }

    Ok(out)
}

#[derive(Default)]
struct Spec {
    left: bool,
    plus: bool,
    space: bool,
    alt: bool,
    zero: bool,
    width: usize,
    precision: Option<usize>,
}

/// Parse a width or precision of at most two digits, as Lua 5.1 and 5.4 both do.
fn parse_count(fmt: &[u8], i: &mut usize) -> Result<Option<usize>, StdString> {
    let start = *i;
    while *i < fmt.len() && fmt[*i].is_ascii_digit() {
        *i += 1;
    }
    match *i - start {
        0 => Ok(None),
        1 | 2 => Ok(Some(
            std::str::from_utf8(&fmt[start..*i])
                .expect("ascii digits are utf-8")
                .parse()
                .expect("at most two digits"),
        )),
        _ => Err("invalid format (width or precision too long)".to_owned()),
    }
}

fn int_arg(v: Value<'_>, arg_number: usize) -> Result<i64, StdString> {
    if let Some(n) = v.to_integer() {
        Ok(n)
    } else if v.to_number().is_some() {
        Err(format!(
            "bad argument #{arg_number} to 'format' (number has no integer representation)"
        ))
    } else {
        Err(format!(
            "bad argument #{arg_number} to 'format' (number expected, got {})",
            v.type_name()
        ))
    }
}

fn num_arg(v: Value<'_>, arg_number: usize) -> Result<f64, StdString> {
    v.to_number().ok_or_else(|| {
        format!(
            "bad argument #{arg_number} to 'format' (number expected, got {})",
            v.type_name()
        )
    })
}

/// Write `body` with the padding and sign/prefix rules from `spec`.
///
/// `numeric` is true when the `0` flag applies; for strings and characters, C leaves it undefined
/// and we pad with spaces.
fn pad(out: &mut Vec<u8>, spec: &Spec, prefix: &[u8], body: &[u8], numeric: bool) {
    let fill = spec.width.saturating_sub(prefix.len() + body.len());
    if spec.left {
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
        out.resize(out.len() + fill, b' ');
    } else if spec.zero && numeric {
        out.extend_from_slice(prefix);
        out.resize(out.len() + fill, b'0');
        out.extend_from_slice(body);
    } else {
        out.resize(out.len() + fill, b' ');
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
    }
}

fn sign_prefix(spec: &Spec, negative: bool) -> &'static [u8] {
    if negative {
        b"-"
    } else if spec.plus {
        b"+"
    } else if spec.space {
        b" "
    } else {
        b""
    }
}

fn format_int(out: &mut Vec<u8>, spec: &Spec, conv: u8, n: i64) {
    let (prefix, digits): (&[u8], StdString) = match conv {
        b'd' | b'i' => (sign_prefix(spec, n < 0), n.unsigned_abs().to_string()),
        _ => {
            let u = n as u64;
            let digits = match conv {
                b'o' => format!("{u:o}"),
                b'x' => format!("{u:x}"),
                b'X' => format!("{u:X}"),
                _ => u.to_string(),
            };
            let prefix: &[u8] = match conv {
                b'x' if spec.alt && u != 0 => b"0x",
                b'X' if spec.alt && u != 0 => b"0X",
                _ => b"",
            };
            (prefix, digits)
        }
    };

    let mut digits = digits;
    if let Some(p) = spec.precision {
        if p == 0 && digits == "0" {
            digits.clear();
        }
        while digits.len() < p {
            digits.insert(0, '0');
        }
    }
    if conv == b'o' && spec.alt && !digits.starts_with('0') {
        digits.insert(0, '0');
    }

    // C ignores the `0` flag for integer conversions that have a precision.
    pad(
        out,
        spec,
        prefix,
        digits.as_bytes(),
        spec.precision.is_none(),
    );
}

fn format_float(out: &mut Vec<u8>, spec: &Spec, conv: u8, n: f64) {
    let upper = conv.is_ascii_uppercase();
    let negative = n.is_sign_negative() && !n.is_nan();
    let a = n.abs();
    let prefix = sign_prefix(spec, negative);

    let mut body = if a.is_nan() {
        "nan".to_owned()
    } else if a.is_infinite() {
        "inf".to_owned()
    } else {
        let precision = spec.precision.unwrap_or(6);
        match conv {
            b'f' | b'F' => fixed(a, precision, spec.alt),
            b'e' | b'E' => exponent(a, precision, spec.alt),
            _ => general(a, precision, spec.alt),
        }
    };

    if upper {
        body.make_ascii_uppercase();
    }

    pad(out, spec, prefix, body.as_bytes(), a.is_finite());
}

fn fixed(a: f64, precision: usize, alt: bool) -> StdString {
    let mut s = format!("{a:.precision$}");
    if alt && precision == 0 {
        s.push('.');
    }
    s
}

/// Scientific notation with at least two exponent digits, e.g. `1.500000e+02`.
fn exponent(a: f64, precision: usize, alt: bool) -> StdString {
    let s = format!("{a:.precision$e}");
    let (mantissa, exp) = s.split_once('e').expect("exponent format has an 'e'");
    let exp: i32 = exp.parse().expect("rust emits a decimal exponent");
    let mut out = mantissa.to_owned();
    if alt && precision == 0 {
        out.push('.');
    }
    out.push('e');
    out.push(if exp < 0 { '-' } else { '+' });
    out.push_str(&format!("{:02}", exp.unsigned_abs()));
    out
}

/// The `%g` conversion: the shorter of `%e` and `%f` at `precision` significant digits, with
/// trailing zeros removed unless the `#` flag is set.
fn general(a: f64, precision: usize, alt: bool) -> StdString {
    let p = precision.max(1);
    let x: i32 = if a == 0.0 {
        0
    } else {
        let s = format!("{a:.prec$e}", prec = p - 1);
        let (_, exp) = s.split_once('e').expect("exponent format has an 'e'");
        exp.parse().expect("rust emits a decimal exponent")
    };

    let s = if (p as i32) > x && x >= -4 {
        fixed(a, (p as i32 - 1 - x) as usize, alt)
    } else {
        exponent(a, p - 1, alt)
    };

    if alt {
        return s;
    }
    trim_zeros(&s)
}

/// Strip trailing zeros (and a trailing `.`) from the mantissa of a formatted float.
fn trim_zeros(s: &str) -> StdString {
    let (mantissa, exp) = match s.find('e') {
        Some(idx) => (&s[..idx], &s[idx..]),
        None => (s, ""),
    };
    if !mantissa.contains('.') {
        return s.to_owned();
    }
    let trimmed = mantissa.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}{exp}")
}

/// The `%q` conversion: a representation that Lua can read back as the same value.
fn quote(out: &mut Vec<u8>, v: Value<'_>, arg_number: usize) -> Result<(), StdString> {
    match v {
        Value::String(s) => {
            out.push(b'"');
            for &b in s.as_bytes() {
                match b {
                    b'"' => out.extend_from_slice(b"\\\""),
                    b'\\' => out.extend_from_slice(b"\\\\"),
                    b'\n' => out.extend_from_slice(b"\\\n"),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    0 => out.extend_from_slice(b"\\000"),
                    b => out.push(b),
                }
            }
            out.push(b'"');
        }
        Value::Integer(i) => out.extend_from_slice(i.to_string().as_bytes()),
        Value::Number(n) => {
            let s = if n.is_nan() {
                "(0/0)".to_owned()
            } else if n == f64::INFINITY {
                "1e9999".to_owned()
            } else if n == f64::NEG_INFINITY {
                "-1e9999".to_owned()
            } else if n == n.trunc() && n.abs() < 1e15 {
                // Integral floats are written so they read back as floats.
                format!("{n:.1}")
            } else {
                general(n.abs(), 17, false).to_owned()
            };
            let s = if n.is_sign_negative() && !n.is_nan() && !s.starts_with('-') {
                format!("-{s}")
            } else {
                s
            };
            out.extend_from_slice(s.as_bytes());
        }
        Value::Nil | Value::Boolean(_) => out.extend_from_slice(v.display().to_string().as_bytes()),
        other => {
            return Err(format!(
                "bad argument #{arg_number} to 'format' (value has no literal form, got {})",
                other.type_name()
            ))
        }
    }
    Ok(())
}
