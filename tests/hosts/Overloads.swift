import Overloads

precondition(describe(Int32(42)) == "integer")
precondition(describe("42") == "text")
precondition(describe(42, 16) == "radix")
precondition(numberKind(Int32(42)) == 10)
precondition(numberKind(Double(42)) == 20)
let table = Table(value: "seed")
func verify<T: Lookup>(_ view: T) {
    precondition(view.read("0") == 7)
    precondition(view.read(1) == 8)
}
verify(table)
precondition(table.score(Int32(42)) == 3)
precondition(table.score(Double(42)) == 4)
precondition(Table(value: Int32(42)).seed == 42)
precondition(Table(value: Double(42)).seed == 9)
var value: Int32 = 40
precondition(advance(&value) == 41)
precondition(advance(value) == 42 && value == 41)
precondition(dispatch() == 10)
precondition(tag("text") == 3)
precondition(tag(Int32(1)) == 4)
precondition(exercise() == 70)
print("overloads", exercise())
