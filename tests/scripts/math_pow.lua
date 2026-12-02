-- math.pow (Lua 5.1 compatibility): math.pow(x, y) is x ^ y.

assert(math.pow(2, 10) == 1024)
assert(math.pow(2, 10) == 2 ^ 10)
assert(math.pow(2, 0.5) == math.sqrt(2))
assert(math.pow(9, 0) == 1)
assert(math.pow(-2, 3) == -8)
assert(math.pow(2, -1) == 0.5)
assert(math.pow(0, 0) == 1)
assert(math.pow(math.huge, 1) == math.huge)
