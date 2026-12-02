//! Lua-level stress for dead table keys: runtime-built string keys, table keys that are only
//! referenced from the table, removals, and errors unwinding out of table-building code, all
//! running in the VM with the collector interleaved.

use piccolo::{Closure, Executor, ExternError, Lua};

const SCRIPT: &[u8] = br#"
    local t = {}
    for round = 1, ROUNDS do
        for i = 1, 200 do
            local k = "key" .. ((i * 7 + round) % 300)
            if i % 3 == 0 then
                t[k] = nil
            else
                t[k] = { i }
            end
            if i % 11 == 0 then
                pcall(function()
                    local partial = {}
                    partial[k] = {}
                    partial[{}] = 1
                    error("boom " .. k)
                end)
            end
            if i % 17 == 0 then
                local tk = {}
                t[tk] = i
                t[tk] = nil
            end
            if i % 5 == 0 then
                t[i] = i
            end
        end

        local count = 0
        for k, v in pairs(t) do
            assert(v ~= nil)
            count = count + 1
        end
        assert(count >= 0)
    end
"#;

fn run_script(rounds: i64) -> Result<(), ExternError> {
    let mut lua = Lua::full();
    let code = String::from_utf8(SCRIPT.to_vec())
        .unwrap()
        .replace("ROUNDS", &rounds.to_string());
    let executor = lua.try_enter(|ctx| {
        let closure = Closure::load(ctx, None, code.as_bytes())?;
        Ok(ctx.stash(Executor::start(ctx, closure.into(), ())))
    })?;
    lua.execute::<()>(&executor)?;
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "too slow under Miri")]
fn dead_keys_from_lua_scripts() -> Result<(), ExternError> {
    for _ in 0..20 {
        run_script(50)?;
    }
    Ok(())
}
