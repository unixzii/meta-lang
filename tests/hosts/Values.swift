import Values

precondition(checkValues())
var source = Count(current: 1, end: 10)
let old = observe(source) { _ = source.next() }
precondition(old.current == 1 && source.current == 2)
var box = MaybeBox<Int32>(current: 42)
let present: Int32? = box.peek()
precondition(present == 42)
precondition(roundTrip(&box) == 42)
let editor = Editor()
var word = "hello"
editor.apply(&word) { editor.apply($0) }
precondition(word == "hello.")
let span = Span(start: 7, end: 12)
let item: Span.Item? = first(span)
precondition(item == 7 && first(Span(start: 0, end: 0)) == nil)
precondition(Picker().pick(span) == 7)
var pair = Pair(first: 1, second: 2)
pair.swap()
precondition(pair.choose("?") { String($0) } == "2")
var a: Int32 = 5
var b: Int32 = 9
exchange(&a, &b)
increment(&a)
precondition(a == 10 && b == 5)
print("values", countWhere(span) { $0 >= 7 }, item!)
