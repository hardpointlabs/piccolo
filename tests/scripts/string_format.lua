-- string.format, following PUC-Rio Lua for the supported conversions.

local format = string.format

-- Integers.
assert(format("%d", 42) == "42")
assert(format("%i", -7) == "-7")
assert(format("%d", 3.0) == "3")
assert(format("%d", "10") == "10")
assert(format("%5d", 42) == "   42")
assert(format("%-5d|", 42) == "42   |")
assert(format("%05d", -42) == "-0042")
assert(format("%+d", 5) == "+5")
assert(format("% d", 5) == " 5")
assert(format("%.3d", 7) == "007")

-- Unsigned-style conversions.
assert(format("%x", 255) == "ff")
assert(format("%X", 255) == "FF")
assert(format("%#x", 255) == "0xff")
assert(format("%o", 8) == "10")
assert(format("%x", -1) == "ffffffffffffffff")
assert(format("%u", 3) == "3")

-- Characters.
assert(format("%c", 65) == "A")
assert(format("%c%c", 104, 105) == "hi")

-- Strings.
assert(format("%s", "hi") == "hi")
assert(format("%s", nil) == "nil")
assert(format("%s", true) == "true")
assert(format("%s", 12) == "12")
assert(format("%10s", "hi") == "        hi")
assert(format("%-10s|", "hi") == "hi        |")
assert(format("%.2s", "abc") == "ab")

-- Floats.
assert(format("%f", 1.5) == "1.500000")
assert(format("%.2f", 3.14159) == "3.14")
assert(format("%8.3f", -1.5) == "  -1.500")
assert(format("%+.1f", 2) == "+2.0")
assert(format("%5.1f|", math.pi) == "  3.1|")
assert(format("%f", math.huge) == "inf")
assert(format("%f", -math.huge) == "-inf")
assert(format("%e", 12345.678) == "1.234568e+04")
assert(format("%.2E", 0.00012) == "1.20E-04")
assert(format("%g", 100000) == "100000")
assert(format("%g", 1000000) == "1e+06")
assert(format("%g", 0.0001) == "0.0001")
assert(format("%g", 0.00001) == "1e-05")
assert(format("%g", 3.14159265) == "3.14159")
assert(format("%.3g", 2.5) == "2.5")
assert(format("%.14g", 0.1) == "0.1")
assert(format("%g", 0) == "0")
assert(format("%#g", 1.0) == "1.00000")

-- Percent and mixed text.
assert(format("%%") == "%")
assert(format("100%% of %d", 3) == "100% of 3")
assert(format("no conversions") == "no conversions")
assert(format("%d-%s-%5.2f", 1, "x", 2.5) == "1-x- 2.50")

-- %q.
assert(format("%q", 'a"b\\c\nd') == '"a\\"b\\\\c\\\nd"')
assert(format("%q", 1) == "1")
assert(format("%q", nil) == "nil")

-- Errors.
assert(not pcall(format, "%d", 1.5))
assert(not pcall(format, "%d"))
assert(not pcall(format, "%d", {}))
assert(not pcall(format, "%y", 1))
assert(not pcall(format, "%123d", 1))
assert(not pcall(format, "%"))

-- NaN prints with the sign bit of the platform's NaN, as C printf does. The sign of `0 / 0`
-- differs between CPUs, so only the unsigned NaN is checked exactly.
do
    local nan = string.format("%g", 0 / 0)
    assert(nan == "nan" or nan == "-nan")
    assert(string.format("%g", math.abs(0 / 0)) == "nan")
    assert(string.format("%05g", math.abs(0 / 0)) == "  nan")
end
