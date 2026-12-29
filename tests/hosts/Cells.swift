import Cells

let cell: Box<Int32> = Box(initial: 3)
let source = cell
precondition(cell === source)
precondition(readThroughAlias(cell, 9) == 9)
precondition(source.read() == 9)
precondition(demo() == 42)
print("cells", demo(), source.read())
