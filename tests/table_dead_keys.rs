//! Stress tests for table keys that are removed (their entries become dead) and then garbage
//! collected, interleaved with insertions that grow the table.
//!
//! A removed `String` or `Table` key stays in the map part of the table as a `Key::Dead` pointer
//! until the map is next rebuilt. The table does not keep such keys alive, so the objects can be
//! collected and their addresses reused. These tests exercise that lifecycle.

use piccolo::{Lua, Table, Value};
use rand::{rngs::SmallRng, Rng, SeedableRng};

/// Runs a random mix of inserts, removals, and collections against one table, checking after each
/// round that every entry is reachable by its own key.
fn run_random_mutation(seed: u64, rounds: usize, ops_per_round: usize) {
    let mut lua = Lua::core();
    let root = lua.enter(|ctx| ctx.stash(Table::new(&ctx)));
    let mut rng = SmallRng::seed_from_u64(seed);

    for round in 0..rounds {
        lua.enter(|ctx| {
            let t = ctx.fetch(&root);

            for _ in 0..ops_per_round {
                match rng.gen_range(0..8) {
                    // Strings are interned, so re-inserting a removed string gets a new address.
                    0 | 1 => {
                        let k = ctx.intern(format!("s{}", rng.gen_range(0..64)).as_bytes());
                        t.set(ctx, k, rng.gen::<i64>()).unwrap();
                    }
                    // Tables referenced only from `t` after this scope, so they can be collected.
                    2 => {
                        let k = Table::new(&ctx);
                        t.set(ctx, k, rng.gen::<i64>()).unwrap();
                    }
                    // Integer keys that drive array growth.
                    3 => {
                        let k = rng.gen_range(1..=128i64);
                        t.set(ctx, k, rng.gen::<i64>()).unwrap();
                    }
                    // Removals: pick an existing entry and clear it.
                    4 | 5 => {
                        let count = t.iter().count();
                        if count > 0 {
                            let (k, _) = t.iter().nth(rng.gen_range(0..count)).unwrap();
                            t.set(ctx, k, Value::Nil).unwrap();
                        }
                    }
                    // Removes a string key by content, which hits its dead entry if present.
                    6 => {
                        let k = ctx.intern(format!("s{}", rng.gen_range(0..64)).as_bytes());
                        t.set(ctx, k, Value::Nil).unwrap();
                    }
                    _ => {
                        // Unreferenced garbage, so collections triggered here can reclaim it.
                        Table::new(&ctx);
                    }
                }
            }

            // Every entry must be found by its own key.
            let entries: Vec<_> = t.iter().collect();
            for (k, v) in entries {
                assert!(
                    matches!((t.get_value(ctx, k), v), (Value::Integer(a), Value::Integer(b)) if a == b),
                    "round {round}: lost entry {k:?}"
                );
            }
        });

        if rng.gen_bool(0.5) {
            lua.gc_collect();
        }
    }
}

#[test]
#[cfg_attr(miri, ignore = "too slow under Miri")]
fn dead_keys_random_small() {
    for seed in 0..8 {
        run_random_mutation(seed, 40, 64);
    }
}

#[test]
#[cfg_attr(miri, ignore = "too slow under Miri")]
fn dead_keys_random_churn() {
    for seed in 100..102 {
        run_random_mutation(seed, 100, 256);
    }
}

/// Same operations as `run_random_mutation`, but each operation is its own `Lua::enter`, so the
/// incremental collector advances between every mutation rather than only between rounds.
fn run_interleaved(seed: u64, ops: usize) {
    let mut lua = Lua::core();
    let root = lua.enter(|ctx| ctx.stash(Table::new(&ctx)));
    let mut rng = SmallRng::seed_from_u64(seed);

    for op in 0..ops {
        let choice = rng.gen_range(0..8);
        let pick = rng.gen_range(0..64i64);
        let value = rng.gen::<i64>();
        lua.enter(|ctx| {
            let t = ctx.fetch(&root);
            match choice {
                0 | 1 => {
                    let k = ctx.intern(format!("s{pick}").as_bytes());
                    t.set(ctx, k, value).unwrap();
                }
                2 => {
                    let k = Table::new(&ctx);
                    t.set(ctx, k, value).unwrap();
                }
                3 => {
                    t.set(ctx, pick + 1, value).unwrap();
                }
                4 | 5 => {
                    let count = t.iter().count();
                    if count > 0 {
                        let (k, _) = t.iter().nth(pick as usize % count).unwrap();
                        t.set(ctx, k, Value::Nil).unwrap();
                    }
                }
                6 => {
                    let k = ctx.intern(format!("s{pick}").as_bytes());
                    t.set(ctx, k, Value::Nil).unwrap();
                }
                _ => {}
            }

            if op % 32 == 0 {
                for (k, v) in t.iter().collect::<Vec<_>>() {
                    assert!(
                        !t.get_value(ctx, k).is_nil() && !v.is_nil(),
                        "op {op}: lost entry {k:?}"
                    );
                }
            }
        });
    }
}

#[test]
#[cfg_attr(miri, ignore = "too slow under Miri")]
fn dead_keys_interleaved_gc() {
    for seed in 200..206 {
        run_interleaved(seed, 20_000);
    }
}
