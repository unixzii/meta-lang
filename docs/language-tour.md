# A tour of Meta

Give a little plotter the instructions `RRDDLLUU`. It moves right twice,
down twice, left twice and up twice. It draws this map.

```text
+##..
#.#..
###..
```

A dot means the square is empty, `#` means one visit and `+` means two or
more. That `+` in the corner tells you the plotter came back to the start.
Change the instructions and you can draw a staircase, retrace a line or
walk off the edge of the map.

You'll write the plotter in Meta and run it from JavaScript. Meta compiles
to source code. Your host program imports the generated code and decides
when to call it. You can also [run the same plotter from Swift](#run-it-from-swift).

1. [Print a row](#print-a-row) with functions, loops and a list.
2. [Move across the map](#move-across-the-map) with records and operators.
3. [Read a route](#read-a-route) and explain mistakes with `Result` and patterns.
4. [Count visits](#count-visits) with a class, an interface and a map.
5. [Draw the route](#draw-the-route) and customize it with closures and overloads.
6. [Extend the plotter](#extend-the-plotter) with [JSON](#load-a-drawing-from-json),
   [geometry](#place-a-square-on-screen), [SIMD](#color-a-square),
   [native functions](#call-a-host-function) and [async work](#wait-for-two-routes).

## Print a row

Build the compiler at the repository root with Rust 1.88 or later. Use
Node.js 22 or later for the JavaScript examples. These commands create a
scratch directory and leave your shell there for the rest of the tour.

```sh
cargo build --locked -p metac
metac="$PWD/target/debug/metac"
mkdir -p generated/tour
cd generated/tour
```

Create `Trail.meta`. Start with a function that picks a symbol for one square.

```meta
import Collections

export func glyph(visits: Int32) -> String {
    if visits == 0 { return "." }
    if visits == 1 { return "#" }
    return "+"
}
```

Read the signature from left to right. `export` makes the function available
to the host. `func` gives it a name, `visits: Int32` names and types its
argument, and `-> String` says what it returns. The first matching `return`
ends the call. An `if` needs a `Bool`, which is what `==` produces.

Save this next block in `play.mjs` beside `Trail.meta`.

```js
import * as trail from "./out/Trail.mjs";
console.log(trail.glyph(0), trail.glyph(1), trail.glyph(2)); // . # +
```

Compile and run it.

```sh
"$metac" Trail.meta -t js -o out && node play.mjs
```

You should see `. # +`. Look in `out` for the ES module and its TypeScript
declarations. If you edit only the JavaScript, `node play.mjs` is enough.

**Until the Swift section, append each Meta block to `Trail.meta` and each
JavaScript block to `play.mjs`.** Repeat the command above after each step.
The comments show the new output. To check a change without generating
files, run `"$metac" Trail.meta -t js --check`. Undo experiments before
adding the next block.

### Turn a list of counts into text

The first row of our map has five squares. Write a loop so you can print
it without calling `glyph` five times yourself.

```meta
export func row(counts: List<Int32>) -> String {
    var text = ""
    for count in counts {
        let mark = glyph(visits: count)
        text += mark
    }
    return text
}

export func sampleRow() -> String {
    return row(listOf(2, 1, 1, 0, 0))
}
```

```js
console.log(trail.sampleRow());                      // +##..
console.log(trail.row(trail.listOf(0, 1, 2, 1, 0))); // .#+#.
```

`import Collections` loads a library embedded in the compiler. `listOf`
infers the element type from its arguments. `List<Int32>` means a list
of signed 32-bit integers. In JavaScript, use the generated `trail.listOf`
to supply the methods a Meta list needs.

`let` keeps a binding fixed. `var` lets you replace its value. Here `text`
starts as an empty string and `+=` appends one mark per iteration.
Meta infers `String` for both `text` and `mark`. You could spell out
`var text: String = ""`.

`for` visits the counts in order. Use `continue` to skip the rest of one
iteration or `break` to leave the loop early. For example, put
`if count == 0 { continue }` before `let mark` and the dots disappear.

In Meta, `glyph(visits: count)` and `glyph(count)` call the same function.
Labels are optional. When present, they must match the parameter names.
Arguments always follow declaration order.

> **Try it.** Pass `listOf<Int32>()` to `row`. An empty list has no first
> element to suggest a type, so the explicit type argument is handy.
> Predict how many times the loop body runs.

## Move across the map

Number the columns from 0 to 4 and the rows from 0 to 2. The origin is at
the top left. Moving down increases `y`. A pair of integers can describe
either a location or the change in position for one step.

### Operator overloading

```meta
export struct Cell {
    var x: Int32
    var y: Int32

    mutating func move(by: Cell) {
        this.x += by.x
        this.y += by.y
    }

    func isInside() -> Bool {
        return this.x >= 0 && this.x < 5 && this.y >= 0 && this.y < 3
    }

    @operator("+")
    inline func moved(by: Cell) -> Cell {
        return Cell(this.x + by.x, this.y + by.y)
    }
}

export func firstStep() -> Cell {
    let start = Cell(x: 0, y: 0)
    let right = Cell(1, 0)
    return start + right
}
```

```js
const first = trail.firstStep();
console.log(first.x, first.y, first.isInside()); // 1 0 true
console.log(new trail.Cell(-1, 0).isInside());   // false
```

A `struct` is a value. Its constructor takes fields in declaration order.
In a method, `this` is the value you called it on. A `mutating func`
can change its `var` fields. A `let` field stays fixed throughout the
value's lifetime.
The four comparisons in `isInside` stop at the first false one. Use `||`
to stop at the first true one and `!` to reverse a condition.

`@operator("+")` makes `start + right` a call to `start.moved(by: right)`.
The result is a new `Cell`. The original `start` still equals `Cell(0, 0)`.
Meta compares records like `Cell` field by field. From JavaScript, use
the named method and compare the fields yourself.

The compiler looks for an operator on the **left** operand. You can bind
`+`, `-`, `*`, `/` and `%` to methods with one argument and unary `-` to a
method with none. Precedence stays the same. For a mutable position, write
`position = position + right`. Compound assignment has no custom overload.

`inline` asks Meta to substitute the single expression at the call site.
Each argument still evaluates once, in order. Remove `inline` and the same
operator works through a method call.

### Change a position in place

Pass a position to a helper that moves it and checks the new coordinates.

```meta
func advance(position: inout Cell, by: Cell) -> Bool {
    position.move(by)
    return position.isInside()
}

export func copyProbe() -> Bool {
    let start = Cell(0, 0)
    var next = start
    return advance(&next, Cell(1, 0)) && start.x == 0 && next.x == 1
}
```

```js
console.log(trail.copyProbe()); // true
```

Assigning `start` to `next` gives the two bindings independent values.
`inout` gives the helper temporary write access to the caller's storage.
The `&` marks that access at the call site. A normal parameter is read-only.
Use a `var`, a writable field or a subscript with matching read and write
methods. Two `inout` arguments in one call must access disjoint storage.

### Decode a direction

Letters other than `R`, `D`, `L` and `U` have no corresponding step.
Use `Cell?` for a result that can be a cell or `null`.

```meta
export func step(symbol: String) -> Cell? {
    return switch symbol {
        case "R": Cell(1, 0)
        case "D": Cell(0, 1)
        case "L": Cell(-1, 0)
        case "U": Cell(0, -1)
        default: null
    }
}

export func preview(symbol: String) -> Cell {
    let start = Cell(0, 0)
    let delta = step(symbol) ?? Cell(0, 0)
    return start + delta
}
```

```js
console.log(trail.step("?"));               // null
console.log(trail.preview("?").x);          // 0
console.log(trail.preview("D").y);          // 1
console.log(trail.preview("L").isInside()); // false
```

A `switch` expression returns the value of the first matching arm. Only
that arm runs. A string can have other values, so `default` covers the rest.
`??` evaluates its right side only when the left side is `null`. Use `null`
for absence at the JavaScript boundary too.

A preview can ignore a typo. When we read a whole route we'll want to
tell the person typing it exactly where things went wrong.

## Read a route

Start with the origin in a list. Read one symbol at a time and append
each position. Stop at the first unknown symbol or the first step outside
the grid. Those two failures need different information.

An `enum` names alternatives. Each case can carry its own data, called
associated values. We'll use one enum for the two mistakes and another,
`Result<T, E>`, for the choice between success and failure. The compiler
imports `Result` from the [Prelude](../stdlib/Prelude.meta) automatically.

```meta
export enum RouteError {
    case unknown(symbol: String, index: Int32)
    case outside(Cell)
}

export func walk(route: String) -> Result<List<Cell>, RouteError> {
    var position = Cell(0, 0)
    var path = listOf(position)
    let end = route.scalarCount
    var i = 0
    while i < end {
        let symbol = route.sliceScalars(i, i + 1)
        if let delta = step(symbol) {
            if !advance(&position, delta) { return .err(.outside(position)) }
            path.add(position)
        } else {
            return .err(.unknown(symbol: symbol, index: i))
        }
        i += 1
    }
    return .ok(path)
}
```

```js
const trip = trail.walk("RRD");
if (trip.tag === "ok") console.log(trip.value.size); // 4
const typo = trail.walk("R?D");
if (typo.tag === "err") console.log(typo.value.symbol, typo.value.index); // ? 1
```

The four positions for `"RRD"` are `(0,0)`, `(1,0)`, `(2,0)` and `(2,1)`.
The successful result `.ok(path)` carries the whole list. For `"R?D"`,
`.err(.unknown(symbol: "?", index: 1))` carries both the typo and its
zero-based position. In JavaScript, check `tag` before reading `value`.

Each iteration of `while` starts by checking its condition. `if let`
unwraps a present value. Inside that branch, `delta` has type `Cell`, so
you can add it to `position`. The `else` branch handles absence.

`sliceScalars(i, i + 1)` includes the first index and excludes the second.
Meta counts Unicode scalars. `"é"` has one scalar and `"e\u{301}"` has
two. The strings look alike but compare unequal with `==`.
Use `utf8Count` for bytes. Repeated slicing can
be expensive on long input. This plotter is meant for short routes.

Each call to `path.add(position)` stores the current coordinates. The next
move leaves every recorded position intact. Lists themselves are values
too. Try editing a copy of the path.

```meta
export func tryDetour() -> Int32 {
    let path = listOf(Cell(0, 0), firstStep())
    var edited = path
    edited[1].move(Cell(0, 1))
    return path[1].y * 10 + edited[1].y
}
```

```js
console.log(trail.tryDetour()); // 1
```

The list subscript pairs `get` with `set`. Meta reads the element,
calls `move` and writes the result back to the same index. The index
expression runs once. A list of class instances copies the references,
so both lists can still reach the same objects.

### Match associated values

`Result<T, E>` has two cases, `.ok(T)` and `.err(E)`. The return type of
`walk` supplies `List<Cell>` for `T` and `RouteError` for `E`. That's how
Meta knows which cases a leading dot can refer to. Use a pattern to
unpack just the values needed for a message.

```meta
export func describe(route: String) -> String {
    return switch walk(route) {
        case .ok(path) where path.size == 1: "At the start"
        case .ok: "Ready"
        case .err(.unknown(symbol, _)): "Unknown direction " + symbol
        case .err(.outside(cell)) where cell.y < 0: "Above the map"
        case .err(.outside): "Off the map"
    }
}
```

```js
for (const route of ["", "RR", "R?", "U", "L"]) {
  console.log(trail.describe(route));
}
// At the start
// Ready
// Unknown direction ?
// Above the map
// Off the map
```

A leading dot tests a case at each level. A name like `symbol` binds a
payload for that arm. `_` ignores one value and `.outside` ignores all
of that case's data. You can also match a literal, as in `.unknown("?", _)`.

A `where` guard runs after the pattern matches. If the guard fails,
matching continues. Try deleting the last arm and running `--check`.
The compiler reports `non-exhaustive switch, missing .err(.outside)`.
The guarded arm handles a step above the map, leaving the other three
edges uncovered. Restore the last arm before continuing.

### Find the destination

If only a successful route matters, use `if case`. We can get the last
element from any list with the same small generic function.

```meta
func last<T>(items: List<T>) -> T? {
    return items.getOrNull(items.size - 1)
}

export func destination(route: String) -> Cell? {
    if case .ok(path) = walk(route) {
        return last(path)
    }
    return null
}
```

```js
console.log(trail.destination("RRD").x); // 2
console.log(trail.destination("U"));     // null
```

`T` stands for one type per call. Meta infers `Cell` from `path`, so the
result here is `Cell?`. Unwrap it with `if let` before comparing the cell
with another `Cell`. Calling `last(listOf("R", "D"))` returns a `String?`.
`getOrNull` returns `null` for an invalid index, including `-1` on an empty
list. Use `items[i]` when you know the index is valid. An invalid list
subscript stops execution.

`last` is for use inside Meta, so it doesn't need `export`. Types in a
host-facing signature must also be visible to the host. That's why we
exported both `Cell` and `RouteError`.

## Count visits

A path records *when* each step happened. To print the map, we need to
ask a different question about each square. How many times did we visit it?

Give the drawing code a small interface. It can look up a count with
`grid[cell]`. A class will keep track of the counts as the plotter moves.

```meta
export interface Grid {
    type Position
    func position(x: Int32, y: Int32) -> Position
    @operator("[]")
    func visits(cell: Position) -> Int32
}

export class Board: Grid {
    type Position = Cell
    private var counts: Map<Int32, Int32>

    init(counts: Map<Int32, Int32>) {
        this.counts = counts
    }

    func position(x: Int32, y: Int32) -> Position { return Cell(x, y) }

    func record<C: Iterable<Cell>>(path: C) {
        for cell in path { this.visit(cell) }
    }

    private func key(cell: Cell) -> Int32 {
        return cell.y * 5 + cell.x
    }

    func visits(cell: Cell) -> Int32 {
        if !cell.isInside() { return 0 }
        return this.counts[this.key(cell)] ?? 0
    }

    @operator("[]=")
    func setVisits(cell: Cell, count: Int32) {
        if cell.isInside() {
            this.counts[this.key(cell)] = max(0, count)
        }
    }

    func visit(cell: Cell) {
        this[cell] += 1
    }
}

export func makeBoard() -> Board {
    return Board(mapOf<Int32, Int32>())
}
```

```js
const board = trail.makeBoard();
const origin = new trail.Cell(0, 0);
console.log(board.visits(origin)); // 0
board.visit(origin);
board.visit(origin);
console.log(board.visits(origin)); // 2
```

`Grid` declares an associated type with `type Position`. Each conforming
type picks its own representation. `Board` chooses `Cell`, so
`Board.Position` and `Cell` name the same type.

`Board: Grid` promises to implement `position` and `visits`. The latter inherits the
reader binding from `Grid`. Only `Board` declares the writer. In `visit`,
the right side calls `visits` and the assignment calls `setVisits`. A
writer takes the index first and the assigned value second. A method
without a result returns `Unit`. You can omit `-> Unit`.

The map uses one integer key per square. Row zero gets keys 0 through 4,
row one gets 5 through 9, and so on. The bounds check keeps `(5, 0)` from
sharing a key with `(0, 1)`. A missing map entry returns `null`, so the
first read starts at zero. `Map<K, V>` has value semantics like `List<T>`.
Iteration order is unspecified. Each backend uses its native key equality.
For example, Swift treats `"é"` and `"e\u{301}"` as the same key, while
JavaScript treats them as distinct keys.
If the value type is optional, `containsKey` distinguishes a stored
`null` from a missing entry.

`private` limits access to the class. The factory creates the map and
passes it to `init`. Initialize fields in declaration order using defaults,
parameters or value construction. Do other work such as calling
`mapOf` before constructing the object.

### Choose a map key

A map key can be a `String`, `Bool`, `Int32`, `UInt8`, `Float32` or
`Float64`. That's why the board converts a `Cell` to an integer.
The compiler calls this ability `mapKey`. It follows `K` automatically
through declarations such as a field of type `Map<K, V>` or the return
type of `mapOf<K, V>()`.

To count distinct steps, use each step as a key. Here the map only
appears inside the function body, so declare the requirement explicitly.

```meta
@requires(T, mapKey)
export func distinctCount<T>(steps: List<T>) -> Int32 {
    var seen = mapOf<T, Bool>()
    for step in steps { seen[step] = true }
    return seen.size
}
```

```js
console.log(trail.distinctCount(trail.listOf("R", "R", "D"))); // 2
```

Try removing `@requires(T, mapKey)` and running `--check`. The compiler
points to the call to `mapOf`. Restore the attribute before continuing.

### Share a board

A class has reference identity. Here both bindings reach the same board.
The generic helper only needs the operations promised by `Grid`.

```meta
export func replay(path: List<Cell>) -> Board {
    let board = makeBoard()
    board.record(path)
    return board
}

func countAt<G: Grid>(grid: G, cell: G.Position) -> Int32 {
    return grid[cell]
}

export func visitsAfterStep() -> Int32 {
    let board = makeBoard()
    let shared = board
    board.visit(firstStep())
    return countAt(shared, firstStep())
}
```

```js
console.log(trail.visitsAfterStep()); // 1
const loop = trail.walk("RL");
if (loop.tag === "ok") {
  const replayed = trail.replay(loop.value);
  console.log(replayed.visits(origin), replayed.visits(first)); // 2 1
}
```

Here `sameIdentity(shared, board)` is true. The helper infers `G` as
`Board`, so its second argument must be a `Cell`. Inside `countAt` the
compiler checks each operation against the bound `G: Grid`. For example,
`visit` belongs to `Board` and is unavailable through that bound.

Both structs and classes can implement an interface. Use an interface in
a conformance list or a generic constraint. Store concrete values and pass
them to generic functions for static dispatch.

### Iterate a path

`record` introduces its own type parameter `C`. Its bound
`Iterable<Cell>` requires a method `iterator() -> Cursor` and declares
`type Cursor: Iterator<T>`, with `T` equal to `Cell` here. For a list,
`List<Cell>.Cursor` names `ListIterator<Cell>`. The cursor holds a copy of
the list and advances its own index in `mutating func next()`. Changes to
the source after iteration starts leave the remaining sequence intact.

The loop itself works by matching methods at compile time. It evaluates
the source once, calls `iterator()`, tests `hasNext() -> Bool` and calls
`next()` for each element. All three methods are synchronous. A type can
provide this shape without importing Collections or declaring a conformance.
See [Interfaces.meta](../tests/fixtures/Interfaces.meta) for a small example.

## Draw the route

Our first `row` function took counts from a list and called `glyph`.
Now read the counts from a `Grid` and let the caller choose how to display
them. The type `(Int32) -> String` describes a function we can call once
per square.

```meta
export func render<G: Grid>(grid: G, ink: (Int32) -> String) -> String {
    var picture = ""
    var y = 0
    while y < 3 {
        if y > 0 { picture += "\n" }
        var x = 0
        while x < 5 {
            let count = grid[grid.position(x, y)]
            picture += ink(count)
            x += 1
        }
        y += 1
    }
    return picture
}
```

```js
console.log(trail.render(board, trail.glyph));
// +....
// .....
// .....
```

Use `glyph` to pass the function itself. Writing `glyph(2)` would pass the
string `"+"`. Function values take positional arguments.

### Function overloading

Give `draw` two forms. One takes a custom rule and one supplies the
original `glyph`. The two-argument version uses a `switch` statement
because the successful branch needs several steps.

```meta
export func draw(route: String, ink: (Int32) -> String) -> String {
    switch walk(route) {
        case .ok(path):
            let grid = replay(path)
            return render(grid, ink)
        case .err(.unknown(symbol, _)):
            return "Unknown direction " + symbol
        case .err(.outside):
            return "Off the map"
    }
}

export func draw(route: String) -> String {
    return draw(route, glyph)
}
```

```js
console.log(trail.draw("RRDDLLUU"));
// +##..
// #.#..
// ###..
console.log(trail.draw("RRDDLLUU", n => n ? "X" : "-"));
// XXX--
// X-X--
// XXX--
console.log(trail.draw("RRRRR")); // Off the map
```

Meta chooses an overload using the argument count, static types and
the `&` markers. Functions, methods, interface requirements and class
initializers can all have overloads. Changing only labels, the result type
or `async` can't distinguish two declarations.

An exact match wins over a class upcast or an optional conversion.
If a call is ambiguous, try giving the argument an explicit type. To
choose an overload when passing a function as a value, supply the expected
signature, as in `let plot: (String) -> String = draw`. See
[Overloads.meta](../tests/fixtures/Overloads.meta) for overloaded methods
and initializers.

JavaScript can distinguish these two calls by argument count. Later
we'll [give two numeric overloads different JavaScript names](#color-a-square).

### Capture a value in a closure

To show only squares visited at least twice, pass a rule that remembers
a threshold.

```meta
export func highlight(route: String, minimum: Int32) -> String {
    return draw(route) { count in
        if count >= minimum { return "*" }
        return "."
    }
}
```

```js
console.log(trail.highlight("RRDDLLUU", 2));
// *....
// .....
// .....
```

The braces after `draw(route)` supply its last argument. This **closure**
takes `count` from the renderer and captures `minimum` from `highlight`.
The expected function type supplies the parameter type. A single
expression can omit `return`. In a longer body, `return` exits the closure.

A closure can also outlive the call that created it. Return one that
remembers how many visited squares it has printed.

```meta
export func alternatingInk() -> (Int32) -> String {
    var dark = false
    return { count in
        if count == 0 { return "." }
        dark = !dark
        if dark { return "#" }
        return "o"
    }
}
```

```js
const ink = trail.alternatingInk();
console.log(ink(1), ink(0), ink(1)); // # . o
console.log(trail.draw("RRDDLLUU", trail.alternatingInk()));
// #o#..
// o.#..
// o#o..
```

The captured `var` is shared across calls to the same closure. Creating
a new closure starts with a fresh `dark`. An explicit capture such as
`[initial = dark]` saves an immutable value when the closure is created.
Capturing an object keeps a reference to that object.

> **Try it.** Draw `"RDRD"`. Then change the rule so only the end of the
> route is marked. Can you tell which square came last from a count alone?
> Try passing `destination(route)` to a version of `render` that also knows
> the current `Cell`.

## Run it from Swift

Generate Swift from the same file. Save the Swift block as `main.swift`
in the tour directory.

```swift
print(draw("RRDDLLUU"))
let start = Cell(x: 0, y: 0)
switch walk("RL") {
case .ok(let path):
    print(replay(path).visits(start)) // 2
case .err:
    print("Invalid route")
}
print(draw("RD") { count in count > 0 ? "X" : "." })
```

```sh
"$metac" Trail.meta -t swift -o out
swiftc out/Trail.swift main.swift -o play
./play
```

You'll see the original loop, the number `2` and a short path of three
`X` marks. Swift uses a labeled initializer for `Cell`, positional arguments
for the generated functions and native pattern matching for `Result`.
JavaScript uses a `tag` and payload fields. See [enum values](bindings.md#enum-values)
for the full mapping.

## Extend the plotter

Keep `Trail.meta` as it is. Create a second entry file, `Extras.meta`,
beside it. Put these imports at the top.

```meta
import "Trail.meta"
import JSON
import Geometry
import SIMD
import Concurrency
```

A quoted path is relative to the importing file. Each file loads once.
All declarations share a namespace, so the new code can call `draw`
directly. Compile just `Extras.meta`. It includes the plotter.

Start `extra.mjs` with this line.

```js
import * as app from "./out/Extras.mjs";
```

Append the remaining Meta blocks to `Extras.meta` and the JavaScript
blocks to `extra.mjs`. Run this command after each section.

```sh
"$metac" Extras.meta -t js -o out && node extra.mjs
```

### Load a drawing from JSON

A saved drawing contains a route and an optional threshold. Keep the
JSON handling at the edge so that `highlight` can keep taking an ordinary
string and integer.

```meta
export func openDrawing(text: String) -> String {
    switch parseJSON(text) {
        case .err: return "Invalid JSON"
        case .ok(root):
            if let route = root["route"].string {
                let minimum = root["minimum"].int32 ?? 1
                return highlight(route, max(1, minimum))
            }
            return "Expected a route"
    }
}

export func saveDrawing(route: String, minimum: Int32) -> Result<String, JSONError> {
    return stringifyJSONObject { obj in
        obj["route"] = route
        obj["minimum"] = minimum
    }
}
```

```js
const saved = app.saveDrawing("RRDDLLUU", 2);
if (saved.tag === "ok") console.log(app.openDrawing(saved.value));
// *....
// .....
// .....
console.log(app.openDrawing('{"route":42}')); // Expected a route
console.log(app.openDrawing("{"));            // Invalid JSON
```

A missing field, a JSON null and a value of the wrong type all give
`null` when you ask for `.string`. Inspect `.kind` when the difference
matters. The builder overloads its subscript setter, so the same syntax
writes a string and an integer. See [JSON documents](json.md) for arrays,
nested builders and encoding errors.

### Place a square on screen

The map uses whole squares. A screen layout often needs fractional
coordinates. Convert the indices to `Float64` before scaling them.

```meta
export func center(cell: Cell, side: Float64) -> Point {
    let origin = Point(Float64(cell.x) * side, Float64(cell.y) * side)
    return rectCenter(rectFrom(origin, Size(side, side)))
}
```

```js
const point = app.center(new app.Cell(2, 1), 10);
console.log(point.x, point.y); // 25 15
```

`Geometry` uses [native CoreGraphics types](bindings.md#native-representation-and-inlining)
on Swift and immutable records on JavaScript. An integer literal can take
a floating-point type from context. An integer variable needs an explicit
conversion. This matters for division too. `Float64(5 / 2)` is `2.0`,
while `Float64(5) / 2` is `2.5`.

### Color a square

Suppose the drawing tool accepts opacity either as a byte from 0 to 255
or as a fraction from 0 to 1. Both overloads return a single-precision
number that can scale a color.

```meta
@jsName("byteOpacity")
export func opacity(value: UInt8) -> Float32 {
    return Float32(value) / 255
}

export func opacity(value: Float32) -> Float32 {
    return min(1, max(0, value))
}

export func color(visits: Int32, alpha: UInt8) -> Float32x4 {
    let blue = Float32x4(0, 0, 1, 1)
    let red = Float32x4(1, 0, 0, 1)
    let heat = opacity(Float32(visits) / 2)
    return lerp(blue, red, heat) * opacity(alpha)
}
```

```js
console.log(app.byteOpacity(255), app.opacity(1.5)); // 1 1
const purple = app.color(1, 255);
console.log(purple.x, purple.y, purple.z, purple.w); // 0.5 0 0.5 1
```

`opacity(alpha)` selects the byte overload in Meta. Both parameter
types become JavaScript `number`, so `@jsName` gives that overload its own
[host entry point](bindings.md#exporting-overloads). Swift keeps both names
as `opacity`.

| Use | Meta type | Detail to remember |
| --- | --- | --- |
| Coordinates on the grid | `Int32` | The default for integer literals. Integer division truncates toward zero. |
| A byte channel | `UInt8` | Literals must fit in 0 through 255. `UInt8(n)` keeps the low eight bits of an integer. |
| A color component | `Float32` | Each arithmetic step rounds to single precision. |
| Screen coordinates | `Float64` | The default for decimal literals. |

Integer addition, subtraction and multiplication wrap. `UInt8(-1)` gives
255 in Meta. Passing `-1` directly to `app.byteOpacity` fails validation.
Use an `Int32` parameter and convert inside Meta if you want wrapping at
the boundary.

The four lanes here are red, green, blue and alpha. `lerp` blends the
colors and `*` scales **all four** lanes by opacity. With a vector on the
right, `*` multiplies corresponding lanes. Use `dot` to sum the products.
[SIMD vectors](simd.md) also covers `Float64x2`, `Int32x4` and `UInt8x16`.

### Call a host function

To measure the straight-line distance to the destination, use the
host's square root function. Give Meta one signature and select its
implementation at compile time.

```meta
#if swift
@native("sqrt(_:)", module: "Foundation")
#elseif js
@native("Math.sqrt")
#endif
external func squareRoot(value: Float64) -> Float64

export func distance(route: String) -> Float64? {
    if let end = destination(route) {
        let offset = Float64x2(Float64(end.x), Float64(end.y))
        return squareRoot(lengthSquared(offset))
    }
    return null
}
```

```js
console.log(app.distance("RRDDLLUU")); // 0
console.log(app.distance("RRD"));      // 2.23606797749979
```

The closed loop takes eight steps but ends where it began. `lengthSquared`
computes `x * x + y * y`. The generated Swift file imports Foundation,
and the JavaScript file calls `Math.sqrt`. `--check` validates the selected
declaration. Run each host to check the actual binding. See [native
bindings](bindings.md) for host classes, initializers and overrides.

### Wait for two routes

Let the host fetch two saved routes. To test without a server, pass
an async function that returns strings from memory.

```meta
export async func compareRoutes(load: async (String) -> String) -> String {
    let a = launch { await load("before") }
    let b: Task<String> = launch { await load("after") }
    let before = await a.value()
    let after = await b.value()
    return draw(before) + "\n\n" + draw(after)
}
```

```js
const routes = { before: "RR", after: "RRDDLLUU" };
console.log(await app.compareRoutes(async name => routes[name]));
// ###..
// .....
// .....
//
// +##..
// #.#..
// ###..
```

Both loads are scheduled before the first wait. Each `launch` returns
a task immediately. Calling `await a.value()` again would give the same
result without starting another load. Dropping a handle doesn't cancel
the work. Use `import Concurrency` for `launch` and `Task`. Plain `async`
and `await` work without it.

Every async call needs its own `await`. An async closure can suspend when
its expected type allows it, as the bodies passed to `launch` do here.
Other code may run during a wait. Recheck mutable state before applying
a result.

### Release the board while waiting

A callback stored by the host can keep a board alive. Capture the board
weakly if the result should be discarded after its owner goes away.

```meta
export func makeUpdater(board: Board) -> (String) -> Unit {
    return { [weak board] route in
        if let board {
            if case .ok(path) = walk(route) {
                for cell in path { board.visit(cell) }
            }
        }
    }
}
```

```js
const live = app.makeBoard();
const update = app.makeUpdater(live);
update(await Promise.resolve("RL"));
console.log(live.visits(new app.Cell(0, 0))); // 2
```

Inside the closure, `board` has type `Board?`. The shorthand `if let board`
reads it once and keeps the object alive for that branch. Weak captures
require class instances. In a method, the same pattern works
with `[weak this]`. See [Async.meta](../tests/fixtures/Async.meta) for
an update that checks the receiver after `await`.

### Run the extensions from Swift

Use Swift 6.2 or later on macOS for the async and CoreGraphics examples.
Save this entry point as `Demo.swift`. Compile it with `Extras.swift` alone,
since that file already includes the original plotter.

```swift
@main
struct Demo {
    static func main() async {
        print(center(Cell(x: 2, y: 1), 10)) // (25.0, 15.0)
        print(color(1, 255))               // SIMD4<Float>(0.5, 0.0, 0.5, 1.0)
        print(await compareRoutes { name in name == "before" ? "RR" : "RRDDLLUU" })
    }
}
```

```sh
"$metac" Extras.meta -t swift -o out
swiftc -swift-version 6 -enable-upcoming-feature NonisolatedNonsendingByDefault \
    -parse-as-library out/Extras.swift Demo.swift -o demo
./demo
```

The [async binding guide](bindings.md#async-bindings) explains the Swift
compiler option and how calls inherit the caller's isolation.

## Take it further

Try adding an instruction `"S"` that stays on the current square for one
step. Change just `step`. The first row of `draw("RS")` should now be
`#+...`, and unwrapping `destination("RS")` should give you `Cell(1, 0)`.
Pass `{"route":"RS","minimum":2}` to `openDrawing` as JSON text. Only the
second square should light up. All three functions use `walk`, so the
new instruction works in every caller.
