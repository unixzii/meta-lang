import Collections

let list = MutableList<Int32>([1, 2])
let before = list.toList()
precondition(doubled(before) == [2, 4])
precondition(increment(list, 1) === list)
precondition(list.toList() == [1, 3] && before == [1, 2])
precondition(firstOr([nil] as [Int32?], 9) == 9)
let map = MutableMap<String, Int32?>(["b": 2])
precondition(editMap(map) === map)
precondition(map.containsKey("present") && map.get("present") == nil)
precondition(lookupOr(map.toMap(), "present") == 33)
precondition(lookupOr(map.toMap(), "missing") == 33)
precondition(lookupOr(map.toMap(), "b") == 2)
var original: [[Int32]] = [[1], [2]]
let archive = Archive(rows: original)
original[0].append(2)
archive.visit { row in precondition(row == [1]) }
precondition(archive.rows == [[1], [2]])

var input: [Int32] = [5]
let retained = Retained(box: Box(item: input), choice: .row(input), rows: input)
input[0] = 9
precondition(retained.readBox().item == [5])
guard case .row(let payload) = retained.readChoice() else { fatalError("Lost row") }
precondition(payload == [5] && retained.readRow() == [5])
var returned = retained.readRow()
returned.append(7)
precondition(retained.readRow() == [5])

let rows = MutableList<[Int32]>([input])
let holder = Holder(rows: [])
holder.refresh(rows)
retained.setRow(rows)
rows.set(0, [12])
retained.writeRow(rows)
precondition(rows.toList() == [[12], [9]])
precondition(holder.read() == [[9]] && retained.readRow() == [9])
precondition(gain(MutableList([Float(Double(16_777_217))])) == 16_777_216)

precondition(collectionKind([Int32(1)]) == 1)
precondition(collectionKind(["one": Int32(1)]) == 2)
precondition(collectionKind(Set<Int32>([1])) == 3)
precondition(collectionKind(list) == 4)

precondition(echoSet(["A", "B"]) == ["A", "B"])
precondition(distinctCount([true, false, true]) == 2)
precondition(distinctCount(["é", "e\u{301}"]) == 1)
precondition(distinctCount([Double.nan, Double.nan]) == 2)
precondition(distinctCount([0.0, -0.0]) == 1)
precondition(listProbe() == 32)
precondition(mapProbe() == 9)
print("collections", listProbe(), mapProbe())
