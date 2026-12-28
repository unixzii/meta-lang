import Host
import View

let view = MyView(context: 7)
let native: NativeView = view
native.dispatch(100)
view.setPadding(10)
native.dispatch(5)
view.setPadding(-1)
native.dispatch(9)
precondition(native.events == [7, 100, 84, 5, 1, 9, 9])
print("view", native.events.map(String.init).joined(separator: ","))
