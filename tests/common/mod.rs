//! Shared harness for differential tests, which run the same Lua program in piccolo and in stock
//! PUC-Rio Lua 5.4 and compare what each leaves in the global `RESULT`.
//!
//! The stock interpreter comes from `PICCOLO_STOCK_LUA`, or else from `lua5.4` on `PATH`. If
//! neither is available the tests are skipped, unless `PICCOLO_STOCK_LUA` is set, in which case a
//! missing interpreter is an error. CI sets it, so the check cannot silently disappear there.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use piccolo::{Closure, Executor, Lua, Value};
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

/// The stock interpreter to compare against, if there is one.
pub fn stock_lua() -> Option<&'static str> {
    static STOCK: OnceLock<Option<String>> = OnceLock::new();
    STOCK
        .get_or_init(|| match std::env::var("PICCOLO_STOCK_LUA") {
            Ok(path) => Some(path),
            Err(_) => {
                let found = Command::new("lua5.4")
                    .arg("-v")
                    .output()
                    .map(|out| out.status.success())
                    .unwrap_or(false);
                found.then(|| "lua5.4".to_owned())
            }
        })
        .as_deref()
}

/// Runs `program` in piccolo and returns the bytes it left in `RESULT`.
pub fn run_piccolo(program: &str) -> Result<Vec<u8>, String> {
    let mut lua = Lua::core();
    let exec = lua
        .try_enter(|ctx| {
            let closure = Closure::load(ctx, Some("case.lua"), program.as_bytes())?;
            Ok(ctx.stash(Executor::start(ctx, closure.into(), ())))
        })
        .map_err(|err| format!("piccolo failed to load the case: {err:?}"))?;
    lua.execute::<()>(&exec)
        .map_err(|err| format!("piccolo failed to run the case: {err:?}"))?;
    Ok(lua.enter(|ctx| match ctx.get_global_value("RESULT") {
        Value::String(s) => s.as_bytes().to_vec(),
        _ => Vec::new(),
    }))
}

/// Runs `program` in the stock interpreter and returns what it printed.
pub fn run_stock(bin: &str, program: &str) -> Result<Vec<u8>, String> {
    let script = format!("{program}\nio.write(RESULT)\n");
    let mut child = Command::new(bin)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("could not start {bin}: {err}"))?;
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(script.as_bytes())
        .map_err(|err| format!("could not write the case to {bin}: {err}"))?;
    let out = child
        .wait_with_output()
        .map_err(|err| format!("{bin} did not finish: {err}"))?;
    if !out.status.success() {
        return Err(format!(
            "stock Lua rejected the case: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(out.stdout)
}

/// Runs `program` in piccolo and in stock Lua and fails if `RESULT` differs.
pub fn check_program(program: &str) -> Result<(), TestCaseError> {
    let Some(bin) = stock_lua() else {
        eprintln!("skipping: no stock Lua 5.4 (set PICCOLO_STOCK_LUA to enable)");
        return Ok(());
    };
    let stock = run_stock(bin, program).map_err(TestCaseError::fail)?;
    let ours = run_piccolo(program).map_err(TestCaseError::fail)?;
    prop_assert_eq!(
        String::from_utf8_lossy(&ours),
        String::from_utf8_lossy(&stock),
        "piccolo and stock Lua disagree on:\n{}",
        program
    );
    Ok(())
}
