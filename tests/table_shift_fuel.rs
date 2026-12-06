//! `table.insert` and `table.remove` must return control to the host when they run out of fuel,
//! however many elements they have to shift.

use std::{sync::mpsc, thread, time::Duration};

use piccolo::{Closure, Executor, Fuel, Lua};

/// Runs `source` in steps of `fuel`, for at most `max_steps` steps. Returns the number of steps it
/// took to finish, or `None` if it was still running. Panics if the script raised an error.
fn run_steps(source: &str, fuel: i32, max_steps: usize) -> Option<usize> {
    let mut lua = Lua::core();
    let executor = lua
        .try_enter(|ctx| {
            let closure = Closure::load(ctx, Some("test.lua"), source.as_bytes())?;
            Ok(ctx.stash(Executor::start(ctx, closure.into(), ())))
        })
        .unwrap();

    for step in 1..=max_steps {
        let mut fuel = Fuel::with(fuel);
        if lua.enter(|ctx| ctx.fetch(&executor).step(ctx, &mut fuel).unwrap()) {
            lua.try_enter(|ctx| ctx.fetch(&executor).take_result::<()>(ctx)?)
                .unwrap();
            return Some(step);
        }
    }
    None
}

/// Checks that a script which shifts far too many elements to finish can still be interrupted.
///
/// The script runs on its own thread, so that failing to interrupt it fails the test rather than
/// hanging it.
fn assert_interruptible(length: &str, call: &str) {
    let source = format!(
        "local t = setmetatable({{}}, {{ __len = function() return {length} end }})\n{call}"
    );
    let (sender, receiver) = mpsc::channel();
    let script = source.clone();
    thread::spawn(move || {
        let _ = sender.send(run_steps(&script, 256, 20));
    });
    let steps = receiver
        .recv_timeout(Duration::from_secs(30))
        .unwrap_or_else(|_| panic!("did not return to the host when out of fuel:\n{source}"));
    assert_eq!(steps, None, "expected this not to finish:\n{source}");
}

#[test]
fn remove_is_interruptible() {
    assert_interruptible("math.maxinteger", "table.remove(t, 1)");
}

#[test]
fn remove_with_negative_length_is_interruptible() {
    assert_interruptible("-1", "table.remove(t, math.mininteger)");
}

#[test]
fn insert_is_interruptible() {
    assert_interruptible("math.maxinteger - 1", "table.insert(t, 1, true)");
}

#[test]
fn interrupted_shifts_give_the_right_result() {
    const SOURCE: &str = r#"
        local function new()
            local t = {}
            for i = 1, 100 do t[i] = i end
            return setmetatable(t, { __len = function(self) return rawlen(self) end })
        end

        local t = new()
        assert(table.remove(t, 1) == 1)
        assert(rawlen(t) == 99)
        for i = 1, 99 do if t[i] ~= i + 1 then error(i) end end

        local t = new()
        table.insert(t, 1, "new")
        assert(rawlen(t) == 101)
        assert(t[1] == "new")
        for i = 2, 101 do if t[i] ~= i - 1 then error(i) end end
    "#;

    let steps = run_steps(SOURCE, 1, 100_000).expect("should finish");
    // The two calls shift 199 elements, each of which should have used up a whole step's fuel. The
    // loops avoid function calls, which would use up steps of their own.
    assert!(steps >= 199, "only took {steps} steps");
}
