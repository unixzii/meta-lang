import Operators

let root = document()
guard case .missing = indexed(root),
      case .text("key") = root.field("0").value else {
    fatalError("A string key and an integer index must remain distinct")
}
let child = root.field("items").element(0)
guard case .text("Meta") = child.field("name").value,
      case .integer(1) = child.field("choice").value,
      case .decimal(0.5) = child.field("ratio").value,
      case .boolean(true) = child.field("active").value,
      case .integer(let count) = lookup(root) else {
    fatalError("Unexpected document payload")
}
precondition(count == 42)
child.putInteger("count", 3)
guard case .integer(3) = lookup(root) else { fatalError("Lost document identity") }

let product = arithmetic(Vector(x: 8, y: 4), Vector(x: 5, y: 2))
precondition(product == 30)
precondition(evaluation() == 12342)
print("operators", count, product, evaluation())
