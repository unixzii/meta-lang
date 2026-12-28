import CoreGraphics
import Geometry

let rect = CGRect(x: 3, y: 4, width: -5, height: 6)
let moved = move(rect, 4, 5)
precondition(moved.origin.x == 7 && moved.origin.y == 9)
precondition(moved.size.width == -5 && moved.size.height == 6)
precondition(scaledArea(rect, 2) == -60)

let origin: CGPoint = movedOrigin(rect, 0.25, -1.5)
let size: CGSize = resized(rect, 0.5)
precondition(origin == CGPoint(x: 3.25, y: 2.5))
precondition(size == CGSize(width: -2.5, height: 3))
precondition(areaOfSize(size) == -7.5)
let rebuilt = frame(origin, size)
precondition(rebuilt.origin == origin && rebuilt.size == size)
precondition(center(rect) == CGPoint(x: 0.5, y: 7))
let flat = frame(CGPoint(x: -2, y: 3), CGSize(width: 0, height: -4))
precondition(center(flat) == CGPoint(x: -2, y: 1))
print("geometry", Int(scaledArea(moved, 2)))
