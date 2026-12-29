import Values

let counter = Counter()
let events = MutableList<Int32>([1])
let old = Item(id: 5, done: false, counter: counter, events: events)
let current = finish([old], 0)[0]
precondition(!old.done && current.done)
precondition(current.counter === counter && current.events === events)
events.add(2)
counter.value = 5
precondition(old.score == 7 && current.score == 7)
precondition(checkValues())
print("values", current.id, current.score)
