import Collections

var list: List<Int32> = listOf(1)
list.add(2)
let copy = doubled(list)
list.set(0, 7)
list.insert(1, 3)
precondition(list.removeAt(1) == 3)
precondition(copy.get(0) == 1 && list.get(0) == 7)
precondition(copy.size == 4 && copy.get(3) == 4)
precondition(list.getOrNull(-1) == nil)
precondition(firstOr(list, 9) == 7)
var cursor = list.iterator()
list.clear()
precondition(list.isEmpty && firstOr(list, 9) == 9)
precondition(cursor.next() == 7 && cursor.next() == 2 && !cursor.hasNext())

func checkEntries(_ cursor: ListIterator<MapEntry<String, Int32?>>, _ expected: [String: Int32?]) {
    var iterator = cursor
    var remaining = expected
    while iterator.hasNext() {
        let entry = iterator.next()
        let value = remaining.removeValue(forKey: entry.key)
        precondition(value == .some(entry.value))
    }
    precondition(remaining.isEmpty)
}

var map: Map<String, Int32?> = mapOf()
map.put("a", nil)
map.put("b", 2)
map.put("c", 3)
precondition(map.containsKey("a") && !map.containsKey("d"))
precondition(lookupOr(map, "a") == 33)
precondition(lookupOr(map, "missing") == 33)
precondition(lookupOr(map, "b") == 2)
let nullable: List<Int32?> = listOf(nil)
precondition(firstOr(nullable, 9) == 9)
let before = map.entries
map.remove("a")
map.set("b", 4)
map.put("a", 5)
precondition(map.size == 3 && map.get("a") == 5 && map.get("b") == 4)
checkEntries(before.iterator(), ["a": nil, "b": 2, "c": 3])
let iterator = map.iterator()
map.clear()
checkEntries(iterator, ["a": 5, "b": 4, "c": 3])
precondition(map.isEmpty)

precondition(distinctCount(listOf(true, false, true)) == 2)
precondition(nested())
precondition(listProbe() == 32)
precondition(mapProbe() == 9)
print("collections", listProbe(), mapProbe())
