use piccolo::{Closure, Executor, ExternError, Lua};

// `gc-arena` paces collection by the number of live `Gc` allocations. Make sure that a script
// producing a large amount of short-lived garbage keeps the heap bounded while it runs, without any
// explicit calls to `Lua::gc_collect`.
#[test]
fn garbage_is_collected_incrementally() -> Result<(), ExternError> {
    let mut lua = Lua::full();
    lua.gc_collect();
    let baseline = lua.total_gc_count();

    let executor = lua.try_enter(|ctx| {
        let closure = Closure::load(
            ctx,
            None,
            &br#"
                local keep = {}
                for i = 1, 200000 do
                    local t = { i, tostring(i), { i } }
                    if i % 1000 == 0 then
                        keep[#keep + 1] = t
                    end
                end
                return #keep
            "#[..],
        )?;

        Ok(ctx.stash(Executor::start(ctx, closure.into(), ())))
    })?;

    // Drive the executor ourselves so we can observe the heap size between steps.
    let mut max_gc_count = 0;
    loop {
        let finished = lua.enter(|ctx| {
            let executor = ctx.fetch(&executor);
            executor.step(ctx, &mut piccolo::Fuel::with(4096)).unwrap()
        });
        max_gc_count = max_gc_count.max(lua.total_gc_count());
        if finished {
            break;
        }
    }

    assert_eq!(lua.execute::<i64>(&executor)?, 200);

    // Roughly 800,000 `Gc` allocations are made over the course of the script, if garbage were not
    // being collected along the way the peak would be far above this.
    assert!(
        max_gc_count < baseline + 100_000,
        "peak gc count {max_gc_count} (baseline {baseline}) suggests garbage is not being collected"
    );

    Ok(())
}

// Dynamically interned strings are held weakly by the interner, make sure they are freed and that
// the interner keeps working after they are.
#[test]
fn interned_strings_are_collected() -> Result<(), ExternError> {
    let mut lua = Lua::core();
    lua.gc_collect();
    let baseline = lua.total_gc_count();

    lua.enter(|ctx| {
        for i in 0..10_000 {
            ctx.intern(format!("interned string {i}").as_bytes());
        }
    });
    assert!(lua.total_gc_count() >= baseline + 10_000);

    lua.gc_collect();
    lua.gc_collect();
    assert!(
        lua.total_gc_count() < baseline + 100,
        "interned strings were not freed: {} live vs baseline {baseline}",
        lua.total_gc_count()
    );

    lua.enter(|ctx| {
        let a = ctx.intern(b"interned string 42");
        let b = ctx.intern(b"interned string 42");
        assert_eq!(a, b);
        assert_eq!(a.as_bytes(), b"interned string 42");
    });

    Ok(())
}
