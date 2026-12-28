import CoreGraphics
import Geometry

let rect = CGRect(x: 3, y: 4, width: -5, height: 6)
let moved = move(rect, 4, 5)
precondition(moved.origin.x == 7 && moved.origin.y == 9)
precondition(moved.size.width == -5 && moved.size.height == 6)
precondition(scaledArea(rect, 2) == -60)
print("geometry", Int(scaledArea(moved, 2)))
