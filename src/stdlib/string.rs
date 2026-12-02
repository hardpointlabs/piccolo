use gc_arena::Rootable;

use crate::{
    meta_ops::StringLib, Callback, CallbackReturn, Context, FromValue, IntoValue, String, Value,
    Variadic,
};

mod format;

/// The longest string `string.rep` will build, in bytes.
const MAX_REP_LEN: usize = i32::MAX as usize;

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
