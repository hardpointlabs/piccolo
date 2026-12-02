-- string.rep(s, n [, sep])

assert(string.rep("ab", 3) == "ababab")
assert(string.rep("ab", 3, ",") == "ab,ab,ab")
assert(string.rep("x", 1, ",") == "x")
assert(string.rep("x", 0) == "")
assert(string.rep("x", 0, ",") == "")
assert(string.rep("x", -1) == "")
assert(string.rep("", 5) == "")
assert(string.rep("", 3, "-") == "--")
assert(string.rep("a", 2, "") == "aa")

-- Method form.
assert(("ab"):rep(2) == "abab")

-- Results can be used like any other string.
assert(#string.rep("abc", 100) == 300)
