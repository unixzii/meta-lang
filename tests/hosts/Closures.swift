import Closures
import Host

let button = NativeButton()
var changes: [Int32] = []
var owner: Controller? = Controller()
weak var probe = owner
owner!.onChange = { changes.append($0) }
owner!.bind(button, 5)
button.click()
button.click()
let send = sendTo(owner)
precondition(send(2))
precondition(changes == [5, 10, 12])
owner = nil
precondition(probe == nil)
button.click()
precondition(!send(7))
precondition(!sendTo(nil)(7))
precondition(changes == [5, 10, 12])

let next = makeCounter(Int32.max)
precondition(next() == Int32.min)
precondition(next() == Int32.min + 1)
precondition(apply(3) { String($0) } == "3")
precondition(Handler(run: { $0 * 2 }).run(3) == 6)
print("closures", exercise(), changes.last!)
precondition(reentrant() == 117)
