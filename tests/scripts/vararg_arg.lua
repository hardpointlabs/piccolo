-- Lua 5.1 `LUA_COMPAT_VARARG`: a vararg function whose body does not use `...` gets an implicit
-- local `arg`, set to `{...}` with `arg.n` holding the number of varargs.

-- The main chunk never gets an implicit `arg`.
assert(arg == nil)

-- `arg.n` and unpacking `arg`.
do
    local function f(...)
        return arg.n, table.unpack(arg)
    end
    local n, a, b, c = f(10, 20, 30)
    assert(n == 3 and a == 10 and b == 20 and c == 30)

    local function g(...)
        return { arg.n, table.unpack(arg) }
    end
    local t = g(10, 20, 30)
    assert(#t == 4 and t[1] == 3 and t[2] == 10 and t[3] == 20 and t[4] == 30)
end

-- Zero varargs: an empty table with `n == 0`.
do
    local function f(...)
        return arg
    end
    local t = f()
    assert(type(t) == "table")
    assert(t.n == 0 and #t == 0)
    local k, v = next(t)
    assert(k == "n" and v == 0 and next(t, k) == nil)
end

-- Nil holes: `n` counts every vararg, including nils.
do
    local function f(...)
        return arg
    end
    local t = f(nil, 2, nil)
    assert(t.n == 3)
    assert(t[1] == nil and t[2] == 2 and t[3] == nil)

    t = f(nil)
    assert(t.n == 1 and t[1] == nil)

    t = f(nil, nil, nil, nil, 5)
    assert(t.n == 5 and t[5] == 5)
end

-- Fixed parameters are not part of `arg`.
do
    local function f(a, b, ...)
        return a, b, arg
    end
    local a, b, t = f(1, 2, 3, 4)
    assert(a == 1 and b == 2 and t.n == 2 and t[1] == 3 and t[2] == 4)

    a, b, t = f(1)
    assert(a == 1 and b == nil and t.n == 0)
end

-- Many varargs, more than one `SetList` flush and more than 255 values.
do
    local function f(...)
        return arg
    end
    local values = {}
    for i = 1, 300 do
        values[i] = i * 2
    end
    local t = f(table.unpack(values))
    assert(t.n == 300)
    for i = 1, 300 do
        assert(t[i] == i * 2)
    end
end

-- Each call gets a fresh table.
do
    local function f(...)
        arg[1] = "changed"
        return arg
    end
    local t1 = f(1)
    local t2 = f(1)
    assert(t1 ~= t2 and t1[1] == "changed" and t2[1] == "changed")
end

-- A body that uses `...` gets no implicit `arg`; `arg` keeps resolving to the global.
do
    arg = "global"

    local function f(...)
        local first = ...
        return first, arg
    end
    local first, a = f(1, 2)
    assert(first == 1 and a == "global")

    local function g(...)
        return select('#', ...), arg
    end
    local n, a2 = g(1, 2, 3)
    assert(n == 3 and a2 == "global")

    arg = nil
end

-- A user-declared local or parameter named `arg` shadows the implicit one.
do
    local function f(...)
        local arg = "local"
        return arg
    end
    assert(f(1, 2) == "local")

    local function g(...)
        do
            local arg = "inner"
            assert(arg == "inner")
        end
        return arg.n
    end
    assert(g(1, 2) == 2)

    local function h(arg, ...)
        return arg
    end
    assert(h("param", 1, 2) == "param")

    local function k(...)
        arg = "reassigned"
        return arg
    end
    assert(k(1) == "reassigned")
    assert(arg == nil)
end

-- Nested functions.
do
    -- `...` in a nested function belongs to that function, so the outer one still gets `arg`.
    local function outer(...)
        local inner = function(...)
            return select('#', ...)
        end
        return arg.n, inner(1, 2, 3, 4)
    end
    local n, inner_n = outer("a", "b")
    assert(n == 2 and inner_n == 4)

    -- A nested vararg function has its own `arg`, shadowing the outer one.
    local function outer2(...)
        local inner = function(...)
            return arg.n, arg[1]
        end
        local inner_n, inner_first = inner("x")
        return arg.n, arg[1], inner_n, inner_first
    end
    local n2, first2, inner_n2, inner_first2 = outer2(1, 2, 3)
    assert(n2 == 3 and first2 == 1 and inner_n2 == 1 and inner_first2 == "x")

    -- A non-vararg nested function captures the outer `arg` as an upvalue, which outlives the call.
    local function outer3(...)
        return function()
            return arg.n, arg[1]
        end
    end
    local get = outer3("kept", 2)
    local n3, first3 = get()
    assert(n3 == 2 and first3 == "kept")

    -- The outer function uses `...`, so only the inner one gets `arg`.
    arg = "global"
    local function outer4(...)
        local count = select('#', ...)
        local inner = function(...)
            return arg.n
        end
        return count, arg, inner(1, 2)
    end
    local count4, a4, inner_n4 = outer4(1)
    assert(count4 == 1 and a4 == "global" and inner_n4 == 2)
    arg = nil
end

-- Methods and global function statements.
do
    local obj = { name = "obj" }
    function obj:m(...)
        return self.name, arg.n, arg[1]
    end
    local name, n, first = obj:m("v")
    assert(name == "obj" and n == 1 and first == "v")

    function vararg_arg_global_fn(...)
        return arg.n
    end
    assert(vararg_arg_global_fn(1, 2, 3) == 3)
    vararg_arg_global_fn = nil
end

-- The shape of Inngest's Redis helper.
do
    local function command(...)
        return select('#', ...), ...
    end
    local function call(cmd, ...)
        return cmd(table.unpack(arg))
    end
    local n, a, b = call(command, "ZCOUNT", "key")
    assert(n == 2 and a == "ZCOUNT" and b == "key")
end
