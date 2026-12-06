-- table.remove follows PUC-Rio Lua 5.4: t[pos] is read and cleared even when pos is #t or
-- #t + 1, and the bounds check is unsigned, so a negative __len allows any positive position.
-- tests/table_remove_differential.rs compares many more cases with stock Lua.

-- Positions equal to the length, including math.mininteger.
for _, len in ipairs({ math.mininteger, -5, 0 }) do
    local t = setmetatable({}, { __len = function() return len end })
    rawset(t, len, "x")
    assert(table.remove(t) == "x")
    assert(rawget(t, len) == nil)

    rawset(t, len, "y")
    assert(table.remove(t, len) == "y")
    assert(rawget(t, len) == nil)
end

-- A negative length makes the bounds check accept every positive position, without shifting.
do
    local t = setmetatable({ "a", "b", "c" }, { __len = function() return -1 end })
    assert(table.remove(t, 2) == "b")
    assert(rawget(t, 1) == "a" and rawget(t, 2) == nil and rawget(t, 3) == "c")
end
do
    -- With length -5, positions 0 and -2 are still rejected: as unsigned, pos - 1 > length.
    local t = setmetatable({}, { __len = function() return -5 end })
    assert(not pcall(table.remove, t, 0))
    assert(not pcall(table.remove, t, -2))
end

-- Position length + 1 reads and clears whatever is there.
do
    local t = setmetatable({}, { __len = function() return 0 end })
    rawset(t, 1, "z")
    assert(table.remove(t, 1) == "z")
    assert(rawget(t, 1) == nil)
end

-- Without metamethods: the element at index 0 of an empty table.
do
    local t = { [0] = "w" }
    assert(table.remove(t) == "w")
    assert(t[0] == nil)

    t[0] = "w"
    assert(table.remove(t, 0) == "w")
    assert(t[0] == nil)
end

-- Metamethods see the same calls as in PUC-Rio Lua.
do
    local log = {}
    local t = setmetatable({}, {
        __len = function() log[#log + 1] = "len" return 0 end,
        __index = function(_, k) log[#log + 1] = "index " .. k return "i" .. k end,
        __newindex = function(_, k, v) log[#log + 1] = "newindex " .. k .. " " .. tostring(v) end,
    })
    assert(table.remove(t) == "i0")
    assert(table.concat(log, ";") == "len;index 0;newindex 0 nil")
end

-- Concatenating math.mininteger must not overflow.
assert("i" .. math.mininteger == "i-9223372036854775808")
