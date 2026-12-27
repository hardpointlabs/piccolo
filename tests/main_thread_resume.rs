use piccolo::{Closure, Executor, ExecutorMode, ExternError, Lua, StashedExecutor};

/// Restarts the given executor with a new script and returns its integer result. Whatever the
/// script does, the executor must always end up `Stopped` once the result is taken.
fn run(lua: &mut Lua, executor: &StashedExecutor, source: &str) -> Result<i64, ExternError> {
    lua.try_enter(|ctx| {
        let closure = Closure::load(ctx, None, source.as_bytes())?;
        ctx.fetch(executor).restart(ctx, closure.into(), ());
        Ok(())
    })?;
    lua.finish(executor).unwrap();
    lua.try_enter(|ctx| {
        let executor = ctx.fetch(executor);
        let result = executor.take_result::<i64>(ctx).unwrap();
        assert_eq!(executor.mode(), ExecutorMode::Stopped);
        result
    })
}

/// Tail calling a coroutine from the main thread must not make that coroutine the main thread of
/// the `Executor`, otherwise restarting the `Executor` resets the coroutine.
#[test]
fn tail_resume_keeps_main_thread() -> Result<(), ExternError> {
    for setup in [
        "gen = coroutine.wrap(count)",
        "local co = coroutine.create(count)
         function gen() return coroutine.continue(co) end",
    ] {
        let mut lua = Lua::core();
        let executor = lua.enter(|ctx| ctx.stash(Executor::new(ctx)));

        let setup = format!(
            "function count()
                coroutine.yield(1)
                coroutine.yield(2)
                error('count failed')
             end
             {setup}
             return gen()"
        );
        assert_eq!(run(&mut lua, &executor, &setup)?, 1);
        assert_eq!(run(&mut lua, &executor, "return gen()")?, 2);

        let err = run(&mut lua, &executor, "return gen()").unwrap_err();
        assert!(err.to_string().contains("count failed"), "{err}");

        assert_eq!(run(&mut lua, &executor, "return 3")?, 3);
    }
    Ok(())
}
