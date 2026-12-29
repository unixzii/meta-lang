import Semantics

precondition(optionalResult(nil) == 17)
precondition(optionalResult(23) == 23)
precondition(missingRecord(nil))
precondition(!missingRecord(pair(1, "a")))
precondition(repeatedCondition() == 3)
precondition(extreme(0, -0.0).sign == .plus)
precondition(extreme(-0.0, 0).sign == .minus)
precondition(extreme(1, .nan) == 1)
precondition(extreme(.nan, 1).isNaN)
precondition(evaluation() == 2434)
precondition(explain(nil) == "missing")
precondition(explain(-1) == "negative")
precondition(explain(0) == "zero")
precondition(explain(7) == "positive")
precondition(pair(11, "hello").second == "hello")
precondition(sumTo(100) == 5050)
precondition(isSquare(Size(width: 7, height: 7)))
precondition(!isSquare(Size(width: 7, height: 4)))
let result = inset(Size(width: 101, height: 80), 60)
precondition(result.width == 1 && result.height == 0)
precondition(unicodeProbe("\u{1f469}\u{200d}\u{1f4bb}"))
precondition(!equalText("e\u{301}", "\u{e9}"))

for argument in CommandLine.arguments.dropFirst() {
    let pair = argument.split(separator: ",")
    print(arithmetic(Int32(pair[0])!, Int32(pair[1])!))
}
