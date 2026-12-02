-- Method calls on strings resolve through the string library (`s:sub(...)` is
-- sugar for `string.sub(s, ...)`).

do
    assert(("abc"):sub(-2) == "bc")
    assert(("abc"):sub(2, 2) == "b")

    local s = "hello"
    assert(s:sub(1, 1) == "h")
    assert(s:sub(-3) == "llo")
    assert(s:len() == 5)
    assert(s:upper() == "HELLO")
    assert(s:lower() == "hello")
    assert(s:reverse() == "olleh")
end

-- Method call results match the explicit `string.*` form.
do
    local s = "method vs function"
    assert(s:sub(3, 8) == string.sub(s, 3, 8))
    assert(s:len() == string.len(s))
    assert(s:byte(1) == string.byte(s, 1))
end

-- Method lookup goes through the shared string library, so overwriting or
-- clearing the `string` global must not break it.
do
    local s = "shared"
    local string_lib = string
    string = nil
    assert(s:sub(1, 3) == "sha")
    assert(s:len() == 6)
    assert(s:upper() == "SHARED")
    string = string_lib
end

-- Unknown method names on strings resolve to nil, which calls as an error.
do
    local ok = pcall(function()
        local s = "x"
        return s:no_such_method()
    end)
    assert(not ok)
end

-- Plain field access on strings is still a lookup, not an assignment target.
do
    local s = "abc"
    assert(s.len == string.len)
    assert(s.no_such_field == nil)
end

-- Assigning a field on a string is an error and must not change the string or
-- the string library.
do
    local ok = pcall(function()
        local s = "abc"
        s.x = 1
    end)
    assert(not ok)
    assert(("abc"):len() == 3)
end
