use crate::{
    meta_ops, BoxSequence, Callback, CallbackReturn, Context, Error, Function, IntoValue, Table,
    Thread, ThreadMode, Value,
};

use super::base::PCall;

fn create_coroutine<'gc>(
    ctx: Context<'gc>,
    function: Value<'gc>,
) -> Result<Thread<'gc>, Error<'gc>> {
    let function: Function = meta_ops::call(ctx, function)?;
    let thread = Thread::new(ctx);
    thread.start_suspended(&ctx, function).unwrap();
    Ok(thread)
}

/// If the given thread cannot be resumed, returns the same error message that PUC-Rio Lua does.
fn check_resumable(thread: Thread<'_>) -> Result<(), &'static str> {
    match thread.mode() {
        ThreadMode::Suspended => Ok(()),
        ThreadMode::Stopped => Err("cannot resume dead coroutine"),
        _ => Err("cannot resume non-suspended coroutine"),
    }
}

pub fn load_coroutine<'gc>(ctx: Context<'gc>) {
    let coroutine = Table::new(&ctx);

    coroutine.set_field(
        ctx,
        "create",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let thread = create_coroutine(ctx, stack.get(0))?;
            stack.replace(ctx, thread);
            Ok(CallbackReturn::Return)
        }),
    );

    coroutine.set_field(
        ctx,
        "resume",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let thread: Thread = stack.from_front(ctx)?;
            if let Err(msg) = check_resumable(thread) {
                stack.replace(ctx, (false, msg));
                return Ok(CallbackReturn::Return);
            }
            Ok(CallbackReturn::Resume {
                thread,
                then: Some(BoxSequence::new(&ctx, PCall)),
            })
        }),
    );

    coroutine.set_field(
        ctx,
        "continue",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let thread: Thread = stack.from_front(ctx)?;
            Ok(CallbackReturn::Resume { thread, then: None })
        }),
    );

    coroutine.set_field(
        ctx,
        "wrap",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let thread = create_coroutine(ctx, stack.get(0))?;
            stack.replace(
                ctx,
                Callback::from_fn_with(&ctx, thread, |&thread, ctx, _, _| {
                    check_resumable(thread).map_err(|msg| msg.into_value(ctx))?;
                    Ok(CallbackReturn::Resume { thread, then: None })
                }),
            );
            Ok(CallbackReturn::Return)
        }),
    );

    coroutine.set_field(
        ctx,
        "status",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let thread: Thread = stack.consume(ctx)?;
            stack.replace(
                ctx,
                match thread.mode() {
                    ThreadMode::Stopped => "dead",
                    ThreadMode::Running | ThreadMode::Waiting => "running",
                    ThreadMode::Normal => "normal",
                    ThreadMode::Result | ThreadMode::Suspended => "suspended",
                },
            );
            Ok(CallbackReturn::Return)
        }),
    );

    coroutine.set_field(
        ctx,
        "yield",
        Callback::from_fn(&ctx, |_, _, _| {
            Ok(CallbackReturn::Yield {
                to_thread: None,
                then: None,
            })
        }),
    );

    coroutine.set_field(
        ctx,
        "yieldto",
        Callback::from_fn(&ctx, |ctx, _, mut stack| {
            let thread: Thread = stack.from_front(ctx)?;
            Ok(CallbackReturn::Yield {
                to_thread: Some(thread),
                then: None,
            })
        }),
    );

    coroutine.set_field(
        ctx,
        "running",
        Callback::from_fn(&ctx, |ctx, exec, mut stack| {
            let current_thread = exec.current_thread();
            stack.replace(ctx, (current_thread.thread, current_thread.is_main));
            Ok(CallbackReturn::Return)
        }),
    );

    ctx.set_global("coroutine", coroutine);
}
