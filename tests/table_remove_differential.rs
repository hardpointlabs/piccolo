//! Differential tests for `table.remove`: piccolo is compared with stock Lua 5.4 on generated
//! tables, metatables and positions.
//!
//! Each case builds a table whose raw contents are a sequence `1..=n` plus a few keys that cannot
//! change its border (so `rawlen` is the same in both interpreters), optionally gives it a
//! metatable with `__len`, `__index` and `__newindex` hooks, and calls `table.remove` once. The
//! hooks log every call they get, so what is compared is:
//!
//! - whether the call succeeded and, if so, every value it returned,
//! - the raw contents of the table afterwards, and of the table `__newindex` writes to, if any,
//! - the order and arguments of every metamethod call.
//!
//! Error messages are not compared: piccolo's do not match stock Lua's yet.
//!
//! Positions and lengths are drawn from values around the table's bounds and the ends of the
//! integer range, where the bounds check has its edge cases. Cases where stock Lua would shift
//! more than [`MAX_SHIFT`] elements (for instance, removing position 1 when `__len` returns
//! `math.maxinteger`) are skipped, since they would not finish.
//!
//! The stock interpreter is found as described in `common`. The number of cases is controlled by
//! `PROPTEST_CASES`.

mod common;

use common::check_program;
use proptest::prelude::*;
use proptest::sample::select;

/// The most elements a case may shift.
const MAX_SHIFT: i128 = 64;

/// Integers near the edges that `table.remove`'s bounds check has to get right.
const EDGE_INTS: &[i64] = &[
    i64::MIN,
    i64::MIN + 1,
    -2,
    -1,
    0,
    1,
    2,
    3,
    4,
    5,
    6,
    7,
    8,
    i64::MAX - 1,
    i64::MAX,
];

/// Keys that can hold a value outside the sequence without changing the border, given that the
/// sequence is at most 6 long.
const EXTRA_KEYS: &[i64] = &[i64::MIN, i64::MIN + 1, -2, -1, 0, i64::MAX - 1, i64::MAX];

const MAX_SEQUENCE: usize = 6;

/// Helpers for each case program.
///
/// `log` appends one metamethod call to the trace. `dump` serialises a table's raw contents in key
/// order; every key in these tests is an integer.
const PRELUDE: &str = r#"
local trace = {}
local function log(...)
    local parts = {}
    for i = 1, select('#', ...) do parts[i] = tostring((select(i, ...))) end
    trace[#trace + 1] = table.concat(parts, " ")
end

local function dump(t)
    local keys = {}
    for k in next, t do keys[#keys + 1] = k end
    table.sort(keys)
    local out = {}
    for i, k in ipairs(keys) do out[i] = string.format("%d=%s", k, tostring(rawget(t, k))) end
    return "{" .. table.concat(out, ",") .. "}"
end

local function result(ok, ...)
    if not ok then return "error" end
    local out = {}
    for i = 1, select('#', ...) do out[i] = tostring((select(i, ...))) end
    return select('#', ...) .. ":(" .. table.concat(out, ",") .. ")"
end

local sink = {}
"#;

#[derive(Debug, Clone)]
enum Len {
    /// `__len` returns this.
    Const(i64),
    /// `__len` returns `rawlen(t)`.
    Raw,
}

#[derive(Debug, Clone)]
enum Index {
    /// `__index` is a function that returns nil.
    FnNil,
    /// `__index` is a function that returns a value naming the key.
    FnValue,
    /// `__index` is a table holding values at these keys.
    Table(Vec<i64>),
}

#[derive(Debug, Clone)]
enum NewIndex {
    /// `__newindex` is a function that stores into the table with `rawset`.
    FnRawset,
    /// `__newindex` is a function that stores into a separate table.
    FnSink,
    /// `__newindex` is a separate table.
    Table,
}

#[derive(Debug, Clone)]
struct Meta {
    len: Option<Len>,
    index: Option<Index>,
    newindex: Option<NewIndex>,
}

#[derive(Debug, Clone)]
enum Pos {
    /// `table.remove(t)`
    Omitted,
    /// `table.remove(t, nil)`
    Nil,
    /// `table.remove(t, n)`
    Int(i64),
}

#[derive(Debug, Clone)]
struct Case {
    /// The table holds `"v1"` .. `"vN"` at `1..=N`.
    sequence: usize,
    /// Keys outside the sequence that also hold a value.
    extra: Vec<i64>,
    meta: Option<Meta>,
    pos: Pos,
}

impl Case {
    /// The length `table.remove` will see.
    fn length(&self) -> i64 {
        match self.meta.as_ref().and_then(|m| m.len.as_ref()) {
            Some(Len::Const(n)) => *n,
            Some(Len::Raw) | None => self.sequence as i64,
        }
    }

    /// Whether stock Lua would finish this case quickly.
    fn is_bounded(&self) -> bool {
        let length = self.length();
        let pos = match self.pos {
            Pos::Omitted | Pos::Nil => length,
            Pos::Int(n) => n,
        };
        (length as i128) - (pos as i128) <= MAX_SHIFT
    }

    /// The Lua program that runs this case and leaves its serialised result in `RESULT`.
    fn program(&self) -> String {
        let mut out = String::from(PRELUDE);

        out.push_str("local t = {");
        for i in 1..=self.sequence {
            out.push_str(&format!("\"v{i}\", "));
        }
        out.push_str("}\n");
        for key in &self.extra {
            out.push_str(&format!("t[{}] = \"x{key}\"\n", lua_int(*key)));
        }

        if let Some(meta) = &self.meta {
            out.push_str("setmetatable(t, {\n");
            match &meta.len {
                None => {}
                Some(Len::Const(n)) => out.push_str(&format!(
                    "    __len = function() log(\"len\") return {} end,\n",
                    lua_int(*n)
                )),
                Some(Len::Raw) => out
                    .push_str("    __len = function(self) log(\"len\") return rawlen(self) end,\n"),
            }
            match &meta.index {
                None => {}
                Some(Index::FnNil) => {
                    out.push_str("    __index = function(_, k) log(\"index\", k) return nil end,\n")
                }
                Some(Index::FnValue) => out.push_str(
                    "    __index = function(_, k) log(\"index\", k) return \"i\" .. k end,\n",
                ),
                Some(Index::Table(keys)) => {
                    out.push_str("    __index = {");
                    for key in keys {
                        out.push_str(&format!("[{}] = \"it{key}\", ", lua_int(*key)));
                    }
                    out.push_str("},\n");
                }
            }
            match &meta.newindex {
                None => {}
                Some(NewIndex::FnRawset) => out.push_str(
                    "    __newindex = function(self, k, v) log(\"newindex\", k, v) rawset(self, k, v) end,\n",
                ),
                Some(NewIndex::FnSink) => out.push_str(
                    "    __newindex = function(_, k, v) log(\"newindex\", k, v) sink[k] = v end,\n",
                ),
                Some(NewIndex::Table) => out.push_str("    __newindex = sink,\n"),
            }
            out.push_str("})\n");
        }

        let call = match self.pos {
            Pos::Omitted => "table.remove(t)".to_owned(),
            Pos::Nil => "table.remove(t, nil)".to_owned(),
            Pos::Int(n) => format!("table.remove(t, {})", lua_int(n)),
        };
        out.push_str(&format!(
            "local r = result(pcall(function() return {call} end))\n\
             RESULT = r .. \" t=\" .. dump(t) .. \" sink=\" .. dump(sink) .. \" trace=\" .. table.concat(trace, \";\")\n"
        ));
        out
    }
}

/// A Lua expression for `n`. `math.mininteger` has no literal: `-9223372036854775808` is the
/// negation of a float.
fn lua_int(n: i64) -> String {
    if n == i64::MIN {
        "math.mininteger".to_owned()
    } else {
        n.to_string()
    }
}

fn edge_int() -> impl Strategy<Value = i64> {
    select(EDGE_INTS.to_vec())
}

fn meta() -> impl Strategy<Value = Meta> {
    let len = prop::option::of(prop_oneof![edge_int().prop_map(Len::Const), Just(Len::Raw)]);
    let index = prop::option::of(prop_oneof![
        Just(Index::FnNil),
        Just(Index::FnValue),
        prop::collection::vec(edge_int(), 0..4).prop_map(Index::Table),
    ]);
    let newindex = prop::option::of(prop_oneof![
        Just(NewIndex::FnRawset),
        Just(NewIndex::FnSink),
        Just(NewIndex::Table),
    ]);
    (len, index, newindex).prop_map(|(len, index, newindex)| Meta {
        len,
        index,
        newindex,
    })
}

fn case() -> impl Strategy<Value = Case> {
    (
        0..=MAX_SEQUENCE,
        prop::collection::vec(select(EXTRA_KEYS.to_vec()), 0..3),
        prop::option::weighted(0.8, meta()),
        prop_oneof![
            1 => Just(Pos::Omitted),
            1 => Just(Pos::Nil),
            6 => edge_int().prop_map(Pos::Int),
        ],
    )
        .prop_map(|(sequence, extra, meta, pos)| Case {
            sequence,
            extra,
            meta,
            pos,
        })
        .prop_filter("stock Lua would shift too many elements", Case::is_bounded)
}

proptest! {
    /// `table.remove` returns the same values, leaves the same table contents and calls the same
    /// metamethods in the same order as stock Lua.
    #[test]
    fn table_remove_matches_stock_lua(case in case()) {
        check_program(&case.program())?;
    }
}
