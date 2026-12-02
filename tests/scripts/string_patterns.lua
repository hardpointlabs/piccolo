-- string.find, string.match, string.gmatch and string.gsub (from upstream PR #129).

-- find returns start, end and captures; nil when there is no match.
do
    local s, e = string.find("hello world", "wor")
    assert(s == 7 and e == 9)
    assert(string.find("hello", "xyz") == nil)
    local s2, e2, cap = string.find("key=value", "(%w+)=")
    assert(s2 == 1 and e2 == 4 and cap == "key")
end

-- plain find treats the pattern literally.
do
    assert(string.find("a.b", ".", 1, true) == 2)
    assert(string.find("a.b", "%.") == 2)
end

-- match returns captures, or the whole match without captures.
do
    assert(string.match("abc123", "%a+") == "abc")
    assert(string.match("abc123", "(%a+)(%d+)") == "abc")
    assert(string.match("abc", "%d") == nil)
end

-- gmatch iterates over matches.
do
    local words = {}
    for w in string.gmatch("one two three", "%a+") do
        words[#words + 1] = w
    end
    assert(#words == 3 and words[1] == "one" and words[3] == "three")
end

-- gsub with a string replacement and a count.
do
    local r, n = string.gsub("hello world", "o", "0")
    assert(r == "hell0 w0rld" and n == 2)
    local r2, n2 = string.gsub("aaa", "a", "b", 2)
    assert(r2 == "bba" and n2 == 2)
end

-- gsub with a table replacement.
do
    local r = string.gsub("$name is $age", "%$(%w+)", { name = "ann", age = "3" })
    assert(r == "ann is 3")
end
