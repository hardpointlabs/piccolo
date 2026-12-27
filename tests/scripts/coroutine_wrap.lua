do
    -- Values pass in both directions across several yields
    local f = coroutine.wrap(function(a, b)
        local c, d = coroutine.yield(a + b, "first")
        local e = coroutine.yield(c * d, nil, "second")
        return e, "done"
    end)

    local a, b = f(1, 2)
    assert(a == 3 and b == "first")
    assert(select("#", a, b) == 2)
    local c, d, e = f(3, 4)
    assert(c == 12 and d == nil and e == "second")
    local g, h = f("last")
    assert(g == "last" and h == "done")
end

do
    -- No values are added when the coroutine yields or returns nothing
    local f = coroutine.wrap(function() coroutine.yield() end)
    assert(select("#", f()) == 0)
    assert(select("#", f()) == 0)
end

do
    -- Errors propagate with the original error value, then leave the coroutine dead
    local err = {}
    local f = coroutine.wrap(function()
        coroutine.yield(1)
        error(err)
    end)

    assert(f() == 1)
    local s, e = pcall(f)
    assert(s == false and e == err)
    local s, e = pcall(f)
    assert(s == false and e == "cannot resume dead coroutine")
end

do
    -- Errors propagate through a function that tail calls the wrapped coroutine. PUC-Rio Lua
    -- prefixes the message with a position here.
    local f = coroutine.wrap(function() error("inner", 0) end)
    local s, e = pcall(function() return f() end)
    assert(s == false and e:find("inner$"))
end

do
    -- Errors raised in a wrapped coroutine can be caught inside of it
    local f = coroutine.wrap(function()
        local s, e = pcall(function()
            coroutine.yield("yielded")
            error("caught", 0)
        end)
        coroutine.yield(s, e)
        return "finished"
    end)
    assert(f() == "yielded")
    local s, e = f()
    assert(s == false and e == "caught")
    assert(f() == "finished")
end

do
    -- Finished coroutines
    local f = coroutine.wrap(function() return 1 end)
    assert(f() == 1)
    for _ = 1, 2 do
        local s, e = pcall(f)
        assert(s == false and e == "cannot resume dead coroutine")
    end

    local co = coroutine.create(function() end)
    assert(coroutine.resume(co) == true)
    local s, e = coroutine.resume(co)
    assert(s == false and e == "cannot resume dead coroutine")
end

do
    -- Coroutines that are running, or are waiting on another coroutine
    local f
    f = coroutine.wrap(function() return pcall(f) end)
    local s, e = f()
    assert(s == false and e == "cannot resume non-suspended coroutine")

    local outer
    outer = coroutine.wrap(function()
        return coroutine.wrap(function() return pcall(outer) end)(), "outer"
    end)
    local s, e = outer()
    assert(s == false and e == "outer")

    local co
    co = coroutine.create(function() return coroutine.resume(co) end)
    local s1, s2, e = coroutine.resume(co)
    assert(s1 == true and s2 == false and e == "cannot resume non-suspended coroutine")
end

do
    -- Generic for iterators, including nested and recursive generators
    local function range(n)
        return coroutine.wrap(function()
            for i = 1, n do
                coroutine.yield(i, i * i)
            end
        end)
    end

    local n, total = 0, 0
    for i, sq in range(4) do
        for j in range(i) do
            n = n + j
        end
        total = total + sq
    end
    assert(n == 20 and total == 30)

    local function walk(tree)
        if tree then
            walk(tree.l)
            coroutine.yield(tree.v)
            walk(tree.r)
        end
    end
    local tree = { v = 2, l = { v = 1 }, r = { v = 4, l = { v = 3 } } }
    local expected = 1
    for v in coroutine.wrap(function() walk(tree) end) do
        assert(v == expected)
        expected = expected + 1
    end
    assert(expected == 5)
end

do
    -- Each wrapped function has its own coroutine
    local function counter()
        local i = 0
        while true do
            i = i + 1
            coroutine.yield(i)
        end
    end
    local a, b = coroutine.wrap(counter), coroutine.wrap(counter)
    assert(a() == 1 and a() == 2 and b() == 1 and a() == 3 and b() == 2)
end

do
    -- `coroutine.running` inside of a wrapped coroutine
    local main = coroutine.running()
    local co, is_main = coroutine.wrap(function() return coroutine.running() end)()
    assert(co ~= main and is_main == false)
    assert(coroutine.status(co) == "dead")
end

do
    -- Arguments are checked when wrapping
    assert(pcall(coroutine.wrap) == false)
    assert(pcall(coroutine.wrap, 5) == false)
end

-- A wrapped function can be tail called from the main thread
return coroutine.wrap(function()
    local _, is_main = coroutine.running()
    assert(is_main == false)
    coroutine.yield(1)
end)()
