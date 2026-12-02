use std::{cell::RefCell, rc::Rc};

use gc_arena::Rootable;

use crate::{
    meta_ops::StringLib, Callback, CallbackReturn, Context, FromValue, IntoValue, String, Value,
    Variadic,
};

mod format;
mod pattern;

use pattern::Cap;

/// The longest string `string.rep` will build, in bytes.
const MAX_REP_LEN: usize = i32::MAX as usize;

/// The Lua value for a capture.
fn cap_value<'gc>(ctx: Context<'gc>, cap: Cap<'_>) -> Value<'gc> {
    match cap {
        Cap::Str(bytes) => Value::String(ctx.intern(bytes)),
        Cap::Pos(pos) => Value::Integer(pos),
    }
}

fn is_truthy(v: Value<'_>) -> bool {
    !matches!(v, Value::Nil | Value::Boolean(false))
}

/// The state of a `string.gmatch` iterator, kept alive by the iterator callback.
#[derive(gc_arena::Collect)]
#[collect(require_static)]
struct GmatchRoot(Rc<RefCell<pattern::Gmatch>>);

pub fn load_string<'gc>(ctx: Context<'gc>) {
    // Populate the shared string library table so method calls on strings see it.
    let string = ctx.singleton::<Rootable![StringLib<'_>]>().0;

    string.set_field(
        ctx,
        "len",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let string = stack.consume::<String>(ctx)?;
            let len = string.len();
            stack.replace(ctx, len);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "byte",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (string, i, j) = stack.consume::<(String, Option<i64>, Option<i64>)>(ctx)?;
            let i = i.unwrap_or(1);
            let substr = sub(string.as_bytes(), i, j.or(Some(i)))?;
            stack.extend(substr.iter().map(|b| Value::Integer(i64::from(*b))));
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "char",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let string = ctx.intern(
                &stack
                    .into_iter()
                    .map(|c| u8::from_value(ctx, c))
                    .collect::<Result<Vec<_>, _>>()?,
            );
            stack.replace(ctx, string);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "sub",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (string, i, j) = stack.consume::<(String, i64, Option<i64>)>(ctx)?;
            let substr = ctx.intern(sub(string.as_bytes(), i, j)?);
            stack.replace(ctx, substr);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "lower",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let string = stack.consume::<String>(ctx)?;
            let lowered = ctx.intern(
                &string
                    .as_bytes()
                    .iter()
                    .map(u8::to_ascii_lowercase)
                    .collect::<Vec<_>>(),
            );
            stack.replace(ctx, lowered);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "reverse",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let string = stack.consume::<String>(ctx)?;
            let reversed = ctx.intern(&string.as_bytes().iter().copied().rev().collect::<Vec<_>>());
            stack.replace(ctx, reversed);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "upper",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let string = stack.consume::<String>(ctx)?;
            let uppered = ctx.intern(
                &string
                    .as_bytes()
                    .iter()
                    .map(u8::to_ascii_uppercase)
                    .collect::<Vec<_>>(),
            );
            stack.replace(ctx, uppered);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "rep",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (string, n, sep) = stack.consume::<(String, i64, Option<String>)>(ctx)?;
            let sep = sep.as_ref().map_or(&[][..], |sep| sep.as_bytes());
            match repeat(string.as_bytes(), n, sep) {
                Some(repeated) => {
                    let repeated = ctx.intern(&repeated);
                    stack.replace(ctx, repeated);
                    Ok(CallbackReturn::Return)
                }
                None => Err("resulting string too large".into_value(ctx).into()),
            }
        }),
    );

    string.set_field(
        ctx,
        "format",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (fmt, Variadic(args)) = stack.consume::<(String, Variadic<Vec<Value>>)>(ctx)?;
            match format::format(fmt.as_bytes(), &args) {
                Ok(formatted) => {
                    let formatted = ctx.intern(&formatted);
                    stack.replace(ctx, formatted);
                    Ok(CallbackReturn::Return)
                }
                Err(msg) => Err(msg.into_value(ctx).into()),
            }
        }),
    );

    string.set_field(
        ctx,
        "find",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (s, p, init, plain) = stack.consume::<(String, String, Option<i64>, Value)>(ctx)?;
            match pattern::find(s.as_bytes(), p.as_bytes(), init, is_truthy(plain)) {
                Ok(Some(found)) => {
                    stack.clear();
                    stack.into_back(ctx, found.start as i64 + 1);
                    stack.into_back(ctx, found.end as i64);
                    for cap in found.captures {
                        stack.into_back(ctx, cap_value(ctx, cap));
                    }
                    Ok(CallbackReturn::Return)
                }
                Ok(None) => {
                    stack.replace(ctx, Value::Nil);
                    Ok(CallbackReturn::Return)
                }
                Err(msg) => Err(msg.into_value(ctx).into()),
            }
        }),
    );

    string.set_field(
        ctx,
        "match",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (s, p, init) = stack.consume::<(String, String, Option<i64>)>(ctx)?;
            match pattern::r#match(s.as_bytes(), p.as_bytes(), init) {
                Ok(Some(found)) => {
                    stack.clear();
                    for cap in found.captures {
                        stack.into_back(ctx, cap_value(ctx, cap));
                    }
                    Ok(CallbackReturn::Return)
                }
                Ok(None) => {
                    stack.replace(ctx, Value::Nil);
                    Ok(CallbackReturn::Return)
                }
                Err(msg) => Err(msg.into_value(ctx).into()),
            }
        }),
    );

    string.set_field(
        ctx,
        "gmatch",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (s, p, init) = stack.consume::<(String, String, Option<i64>)>(ctx)?;
            let state = pattern::Gmatch::new(s.as_bytes().to_vec(), p.as_bytes().to_vec(), init);
            let root = GmatchRoot(Rc::new(RefCell::new(state)));
            let iter = Callback::from_fn_with(&ctx, root, |root, ctx, _, mut stack| {
                stack.clear();
                let next = root.0.borrow_mut().next_with(|caps| {
                    Ok(caps
                        .iter()
                        .map(|cap| cap_value(ctx, *cap))
                        .collect::<Vec<_>>())
                });
                match next {
                    Ok(Some(values)) => {
                        stack.extend(values);
                        Ok(CallbackReturn::Return)
                    }
                    // No more matches: return nothing, which ends a generic `for`.
                    Ok(None) => Ok(CallbackReturn::Return),
                    Err(msg) => Err(msg.into_value(ctx).into()),
                }
            });
            stack.replace(ctx, iter);
            Ok(CallbackReturn::Return)
        }),
    );

    string.set_field(
        ctx,
        "gsub",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let (s, p, repl, n) = stack.consume::<(String, String, Value, Option<i64>)>(ctx)?;
            let (subject, pat) = (s.as_bytes(), p.as_bytes());
            let result = match repl {
                Value::String(_) | Value::Integer(_) | Value::Number(_) => {
                    let repl = repl.into_string(ctx).expect("a string or number converts");
                    pattern::gsub(subject, pat, n, |caps| {
                        pattern::expand_replacement(repl.as_bytes(), caps).map(Some)
                    })
                }
                Value::Table(table) => pattern::gsub(subject, pat, n, |caps| {
                    let key = cap_value(ctx, caps.get(0)?);
                    let value = table.get_value(ctx, key);
                    match value {
                        Value::Nil | Value::Boolean(false) => Ok(None),
                        Value::String(_) | Value::Integer(_) | Value::Number(_) => {
                            let text = value.into_string(ctx).expect("a string or number converts");
                            Ok(Some(text.as_bytes().to_vec()))
                        }
                        other => Err(format!(
                            "invalid replacement value (a {})",
                            other.type_name()
                        )),
                    }
                }),
                Value::Function(_) => {
                    Err("function replacements are not supported by string.gsub".to_owned())
                }
                other => Err(format!(
                    "bad argument #3 to 'gsub' (string/function/table expected, got {})",
                    other.type_name()
                )),
            };
            match result {
                Ok((out, count)) => {
                    stack.clear();
                    stack.into_back(ctx, ctx.intern(&out));
                    stack.into_back(ctx, count);
                    Ok(CallbackReturn::Return)
                }
                Err(msg) => Err(msg.into_value(ctx).into()),
            }
        }),
    );

    ctx.set_global("string", string);
}

/// `string.rep`: `s` repeated `n` times with `sep` between copies. Returns `None` if the result
/// would be longer than [`MAX_REP_LEN`].
fn repeat(s: &[u8], n: i64, sep: &[u8]) -> Option<Vec<u8>> {
    let count = usize::try_from(n).unwrap_or(0);
    if count == 0 {
        return Some(Vec::new());
    }
    let total = s
        .len()
        .checked_mul(count)?
        .checked_add(sep.len().checked_mul(count - 1)?)?;
    if total > MAX_REP_LEN {
        return None;
    }

    let mut out = Vec::with_capacity(total);
    for i in 0..count {
        if i > 0 {
            out.extend_from_slice(sep);
        }
        out.extend_from_slice(s);
    }
    Some(out)
}

fn sub(string: &[u8], i: i64, j: Option<i64>) -> Result<&[u8], std::num::TryFromIntError> {
    let i = match i {
        i if i > 0 => i.saturating_sub(1).try_into()?,
        0 => 0,
        i => string.len().saturating_sub(i.unsigned_abs().try_into()?),
    };
    let j = if let Some(j) = j {
        if j >= 0 {
            j.try_into()?
        } else {
            let j: usize = j.unsigned_abs().try_into()?;
            string.len().saturating_sub(j.saturating_sub(1))
        }
    } else {
        string.len()
    }
    .clamp(0, string.len());

    Ok(if i >= j || i >= string.len() {
        &[]
    } else {
        &string[i..j]
    })
}
