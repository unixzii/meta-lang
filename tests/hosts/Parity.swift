import Parity

precondition(extract([Int32(0), -1, 7]) == 7)
for select in [smaller, larger] {
    precondition(select(.nan, 1).isNaN && select(1, .nan) == 1)
    precondition(select(0, -0.0).sign == .plus && select(-0.0, 0).sign == .minus)
}
precondition(traversal())
precondition(algorithms())
precondition(hostSquare(Int8(16)) == 0)
precondition(arithmetic(2.5))
precondition(wide(0) == 9_007_199_254_740_993)
precondition(unsigned(0) == UInt64.max && unsigned(1) == 0)
precondition(floatLiteral().bitPattern == 0x3f800001)
for x: UInt32 in [0, 1, 65535, 2147483649, .max] {
    precondition(product(x) == UInt32(truncatingIfNeeded: UInt64(x) * UInt64(x)))
}
for x: Double in [.nan, .infinity, -.infinity, 2147483648, -2147483649] {
    precondition(narrow(x) == nil && exact(x) == nil)
}
precondition(narrow(-2.9) == -2 && exact(1.2) == nil && exact(1) == 1)
precondition([Double.nan, -.infinity, .infinity, -1, 127.9, 256].map(clamped) == [0, 0, 255, 0, 127, 255])
for text in ["", "a", "é", "e\u{301}", "👩‍💻", "a☃🐳z", "\0\u{7f}\u{80}\u{800}"] {
    precondition(unicode(text))
    precondition(Parity.reversed(text).unicodeScalars.elementsEqual(text.unicodeScalars.reversed()))
    precondition(bytes(text) == text.utf8.count)
}
print("parity", product(.max), bytes("👩‍💻"))
