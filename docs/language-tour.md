# A tour of Meta

Give a player one point for each letter in a word. Save this function in
`Words.meta` at the root of the repository.

```meta
export func points(word: String) -> Int32 {
    return word.scalarCount
}
```

That's a complete Meta source file. `func` declares a function, `word: String`
names its input and `-> Int32` tells you what it returns. `export` lets another
language call it. The host program decides when to call the function and what
to do with the score.

You'll build a word game that can [validate a turn](#explain-a-rejected-turn),
[score a list of words](#play-a-round) and [pick a winner](#return-the-winning-player).
You can call the same game from JavaScript and Swift.

## Run your first function

With Rust 1.88 or newer and Node.js 22 or newer, run these commands from the
repository root.

```sh
cargo build --locked -p metac
target/debug/metac Words.meta --target js --output generated
```

The compiler writes `generated/Words.mjs` and its TypeScript declarations.
Create `play.mjs` next to `Words.meta`.

```js
import * as game from "./generated/Words.mjs";
console.log(game.points("moon")); // 4
```

Run `node play.mjs`. You should see `4`. Try replacing `"moon"` with `""`
to get `0`, then change it back.
You can run Node again immediately after editing JavaScript. When you change
Meta, regenerate the module first.

```sh
target/debug/metac Words.meta -t js -o generated && node play.mjs
```

Keep both files open. **Append** the declarations to `Words.meta` and
the JavaScript examples with `console.log` to `play.mjs`. Repeat the
command above and compare the last lines of output with the comments.
Undo each “Try it” change before moving on.

Use `target/debug/metac Words.meta -t js --check` to check an edit without
generating files. You can also [run the game from Swift](#run-the-game-from-swift).

## Keep score

Some turns are worth double. Give the caller a second parameter to say
whether the bonus applies.

```meta
export func score(word: String, bonus: Bool) -> Int32 {
    let base = points(word)
    var total: Int32 = base
    if bonus {
        total *= 2
    }
    return total
}

export func openingScore() -> Int32 {
    let first = score(word: "moon", bonus: true)
    let second = score("sun", false)
    return first + second
}
```

```js
console.log(game.score("moon", false)); // 4
console.log(game.openingScore());       // 11
```

Use `let` when a name will keep its value and `var` when you plan to assign
to it again. Meta infers `Int32` for `base` from the result of `points`. You
can leave off `: Int32` on `total` too. Always write the parameter types
and, if the function returns a value, its result type.

Both calls in `openingScore` are valid Meta. Labels help explain what
`true` means, but arguments always follow declaration order. JavaScript
calls the generated function positionally.

An `if` condition must be a `Bool`. Use `==` to compare values, `!=` to test
for inequality and `!` to negate a condition. Combine tests with `&&` and
`||`. Evaluation goes left to right and stops as soon as the answer is known.
Use `else if` and `else` for alternatives.

> **Try it.** Change `var total` to `let total` and run `--check`. Which line
> needs a mutable binding? Restore `var`, then try doubling only words with
> at least four letters using `bonus && base >= 4`. Test with `"sun"` and
> `true`. You should get three points.

### Count letters carefully

What should a single letter be worth? Try these inputs with the original
function.

```js
console.log(game.points("é"));       // 1
console.log(game.points("e\u0301")); // 2
console.log(game.points("🌙"));      // 1
```

Our rule counts Unicode scalars. A visible character can contain several
scalars. In Meta, `"\u{e9}"` is one scalar and `"e\u{301}"` is two. They
compare unequal and occupy different map keys. Equality, ordering and
search preserve the original sequence.

To give a hint, reveal just the first scalar. Test for empty input before
taking a slice.

```meta
export func hint(word: String) -> String {
    if word.isEmpty { return "Pass" }
    return "Starts with " + word.sliceScalars(0, 1)
}
```

```js
console.log(game.hint("moon")); // Starts with m
console.log(game.hint(""));     // Pass
```

`+` joins two strings. `sliceScalars(start, endExclusive)` includes the start
and excludes the end. Use `scalarCount` for the upper limit or `utf8Count`
for the size in bytes. Strings have no integer subscript or `length`.
Slicing can take linear time. For a yes-or-no answer, use
`word.startsWith("m")`, `word.endsWith("n")` or `word.contains("oo")`.

## Represent a turn

Keep the word and its score together so you can pass them to another
function or return them as one value.

```meta
export struct Play {
    let word: String
    let value: Int32
}

export func makePlay(word: String, bonus: Bool) -> Play {
    return Play(word: word, value: score(word, bonus))
}

export func earnedBonus(play: Play) -> Bool {
    return play.value > points(play.word)
}
```

```js
const turn = game.makePlay("moon", true);
console.log(turn.word, turn.value);  // moon 8
console.log(game.earnedBonus(turn)); // true
```

A `struct` is an immutable record. Meta supplies a constructor with one
parameter per field in declaration order. `Play("moon", 8)` works too.
Use a dot to read a field. To change a score, construct a new `Play`.

Two plays with the same fields compare equal in Meta. For example,
`makePlay("sun", false) == Play("sun", 3)` is `true`. Fieldwise equality
works for non-generic records whose fields all support equality. Copying
a record copies any references it contains, so the objects behind those
references stay shared.

## Handle missing input

A player can skip a turn. Write `String?` to accept either a string or
`null`. For a scoreboard, a skipped turn and an empty word can both earn
zero points.

```meta
export func pointsOrZero(input: String?) -> Int32 {
    let word = input ?? ""
    return points(word)
}
```

```js
console.log(game.pointsOrZero(null)); // 0
console.log(game.pointsOrZero(""));   // 0
```

`??` evaluates the fallback only when its left side is `null`. To treat
the two inputs differently, use `if let`. Inside the braces, `word` has
type `String` and you can use its properties directly.

```meta
export func preview(input: String?) -> String {
    if let word = input {
        if word.isEmpty { return "Empty word" }
        return "Playing " + word
    }
    return "Skipped"
}
```

```js
console.log(game.preview(null));  // Skipped
console.log(game.preview(""));    // Empty word
console.log(game.preview("sun")); // Playing sun
```

A nullable type has one state for absence. Give `null` a type when the
context doesn't supply one, as in `let input: String? = null`. Pass
`null` from JavaScript, never `undefined`.

## Explain a rejected turn

The game accepts words of one to seven scalars. A caller needs either a
valid play or a reason to show the player. Use an `enum` to name the
possible reasons and `Result<Play, Problem>` to return one of the two
outcomes.

```meta
enum Problem {
    case skipped, empty, tooLong
}

func checkPlay(input: String?, bonus: Bool) -> Result<Play, Problem> {
    if let word = input {
        if word.isEmpty { return .err(.empty) }
        if word.scalarCount > 7 { return .err(.tooLong) }
        return .ok(makePlay(word, bonus))
    }
    return .err(.skipped)
}
```

The return type tells Meta that `.ok` takes a `Play` and `.err` takes a
`Problem`. The standard library defines `Result<T, E>` in the automatically
imported Prelude. Both type arguments can be ordinary value types. We left `export` off both
declarations because only Meta code needs to see these details.

Use `switch` to get the value out. Each name in parentheses exists only
in its own case.

```meta
export func message(input: String?) -> String {
    switch checkPlay(input, false) {
        case .ok(play):
            return "Accepted " + play.word
        case .err(reason):
            switch reason {
                case .skipped: return "Skipped"
                case .empty: return "Enter a word"
                case .tooLong: return "Use at most seven letters"
            }
    }
}
```

```js
console.log(game.message("moon"));     // Accepted moon
console.log(game.message("sunshine")); // Use at most seven letters
```

A switch must cover every possibility. Cases never fall through. You can
use a final `default:` to cover remaining cases. Write `case .err:` when
you don't need the reason.

> **Try it.** Add `duplicate` to `Problem` and run `--check`. The diagnostic
> points to the switch that needs a new message. Adding a case to the enum
> alone doesn't make the game detect repeated words.

## Match associated values

An enum can carry different data in each case. In a separate file, try
modeling a word lookup with a cached result and a network response.

```meta
export enum Lookup<T> {
    case idle
    case cached(T, Int32)
    case response(status: Int32, T)
}

export func display(result: Result<Lookup<String>, String>) -> String {
    return switch result {
        case .ok(.idle): "Waiting"
        case .ok(.cached(word, age)) where age < 60: word
        case .ok(.cached): "Refresh"
        case .ok(.response(status: 200, word)): word
        case .ok(.response(_, _)): "Try again"
        case .err(message): message
    }
}

export func cachedWord(input: Lookup<String>) -> String? {
    if case .cached(word, _) = input { return word }
    return null
}
```

Construct a value with `Lookup.cached("moon", 3)` or `Lookup<String>.idle`.
With a known destination type, `let saved: Lookup<String> = .cached("moon", 3)`
also works. Supply explicit arguments or a type annotation when inference
cannot determine every generic parameter. In particular, `Result.ok(42)`
alone gives no information about the error type.

Each associated value can have a label. Constructors and patterns follow
declaration order. You can omit a label or spell it exactly as declared.
Use a dot for an enum case at every level. In `.err(.offline)`, `.offline`
tests another case. In `.err(reason)`, `reason` binds the payload to an
immutable local for this arm. An underscore ignores one value. Omitting
the whole parenthesized pattern ignores every payload of that case.

A switch evaluates its subject once. Arms run in source order, and the
first matching arm wins. A synchronous Boolean `where` guard runs after
destructuring. If it returns false, matching continues. Guarded arms never
establish coverage. The compiler rejects unreachable arms and reports a
missing pattern for incomplete matches. Use `if case` for a partial match.

A switch expression has one expression per arm. Its expected type, or the
first arm when there is no expected type, determines the result type. Only
the selected arm evaluates, including any explicit `await` inside it.
Use a switch statement for multiple statements or control flow in an arm.

Literal patterns support `Bool`, `Int32`, `UInt8`, `String` and `null`. Non-null
patterns can match the contents of a nullable value. Strings compare exact
Unicode scalars. Include a wildcard or default for an open set of values
such as strings or integers. Enum equality checks the case and its data,
and requires comparable payloads in every case of the specialization.
Class references inside a value retain their identity. Recursive storage
must pass through a reference.

See the [host representation](bindings.md#enum-values) and the runnable
[enum fixture](../tests/fixtures/Enums.meta).

## Play a round

Add this import **at the top** of `Words.meta`. It loads the
[standard collections](../stdlib/Collections.meta) embedded in the compiler.

```meta
import Collections
```

### Build and traverse a list

Append the following functions at the end of the file. Keep the valid
plays in order and skip the rejected ones.

```meta
func accepted(words: List<String>) -> List<Play> {
    let plays = mutableListOf<Play>()
    for word in words {
        switch checkPlay(word, false) {
            case .ok(play): plays.add(play)
            case .err: continue
        }
    }
    return plays
}

export func roundTotal(words: List<String>) -> Int32 {
    let plays = accepted(words)
    var total = 0
    for play in plays {
        total += play.value
    }
    return total
}
```

```js
const words = game.listOf("moon", "", "sun", "sunshine", "moon");
console.log(game.roundTotal(words)); // 11
```

Use the generated `game.listOf` to pass a Meta list from JavaScript. A
JavaScript array doesn't provide the methods that `List` requires. Inside
Meta, write `listOf("moon", "sun")` and the compiler infers `List<String>`.
An empty list needs a type argument, as in `mutableListOf<Play>()`, or an
expected type from its context. The `let` binding keeps pointing to the
same list while `add` changes its contents.

`for` visits each element in turn. `continue` skips to the next iteration.
To stop early, use `break` in the loop body outside a `switch`. When you
need an index, use `while`. Here's how to average just the first few plays.

```meta
func average(plays: List<Play>, limit: Int32) -> Float64 {
    let count = min(plays.size, limit)
    if count <= 0 { return 0.0 }

    var index = 0
    var total = 0
    while index < count {
        total += plays[index].value
        index += 1
    }
    return Float64(total) / Float64(count)
}

export func practiceAverage() -> Float64 {
    let plays = accepted(listOf("moon", "sun", "stars"))
    return average(plays, 2)
}
```

```js
console.log(game.practiceAverage()); // 3.5
```

Indices start at zero. `plays[index]` calls `get`, which traps for an
invalid index. Use `plays.getOrNull(index)` if the element might be missing.
Here `min` keeps the loop within bounds. Its counterpart `max` picks the
larger number.

Convert both integers **before** dividing. `7 / 2` is `3`, so
`Float64(7 / 2)` is already missing half a point. An integer literal can
take its type from a floating-point context, but an `Int32` variable needs
an explicit conversion.

> **Try it.** Change the limit to `10`, then to `0`. The averages should
> be `4` and `0`. Which check keeps the second call from dividing by zero?

### Keep a copy of the round

A function that takes a `List` can read it. A function that takes a
`MutableList` can also write to it. Both can see the same storage.

```meta
export func history() -> String {
    let words = mutableListOf("sun")
    let live: List<String> = words
    let saved = live.snapshot()
    words[0] = "moon"
    words.add("stars")
    return saved[0] + " -> " + live[0]
}
```

```js
console.log(game.history()); // sun -> moon
```

`live.size` is now two and `saved.size` is still one. Calling `live.add`
would be a type error. Use `snapshot()` for an independent read-only copy
or `toMutableList()` for a copy you can edit. Both copy the list structure
and share any element objects. Mutable lists also support
`insert(index, value)`, `removeAt(index)` and `clear()`.

### Count repeated words with a map

Use the word as the key and its number of appearances as the value.
The first time you see a word, its count is absent.

```meta
func frequencies(plays: List<Play>) -> Map<String, Int32> {
    let counts = mutableMapOf<String, Int32>()
    for play in plays {
        let word = play.word
        counts[word] = (counts[word] ?? 0) + 1
    }
    return counts
}

export func repeatedWords() -> String {
    let plays = accepted(listOf("sun", "moon", "moon", "sun", "stars"))
    let counts = frequencies(plays)
    var names = ""
    for entry in counts {
        if entry.value < 2 { continue }
        if !names.isEmpty { names += ", " }
        names += entry.key
    }
    return names
}
```

```js
console.log(game.repeatedWords()); // sun, moon
```

`counts[word]` returns `Int32?`. On a missing key, `?? 0` supplies the
starting count. Assign with `=` because subscripts don't support `+=`.
When values themselves can be null, use `containsKey` to distinguish a
stored null from a missing key.

Iterating over a map or its `entries` list gives you `MapEntry<K, V>` values
in insertion order. Although `"moon"` reaches two first, `"sun"` was inserted
first. Updating a key with `put` or a subscript preserves its position.
Removing and reinserting it moves it to the end.

Use `String`, `Int32` or a simple enum for portable keys. The compiler
doesn't enforce this restriction. As with lists, you can make a read-only
map with `mapOf<K, V>()`, take a `snapshot()` or copy with `toMutableMap()`.
If you need to change a collection while traversing it, iterate over a
snapshot. A live iterator detects changes the next time it calls `hasNext()`.
The standard map stores entries in a dense list, so indexed access to
entries is fast and removing a key takes linear time.

## Keep a player's score between turns

A play records a single event. A player's total changes throughout the
game. Use a `class` for the player so that every reference to the same
player sees the new total.

First, describe what a scoreboard needs to know about a contestant.
An `interface` lists the properties and methods its users can rely on.

```meta
export interface Scored {
    let name: String
    func tally() -> Int32
}
```

A player implements `Scored` by naming it after the colon and providing
both members. Keep the running total private so callers can change it only
by submitting a valid word.

```meta
export class Player: Scored {
    let name: String
    private var total: Int32 = 0

    init(name: String) {
        this.name = name
    }

    func tally() -> Int32 {
        return this.total
    }

    func submit(input: String?, bonus: Bool) -> Bool {
        switch checkPlay(input, bonus) {
            case .ok(play):
                this.record(play)
                return true
            case .err:
                return false
        }
    }

    private func record(play: Play) {
        this.total += play.value
    }
}
```

```js
const ada = new game.Player("Ada");
console.log(ada.submit("moon", true));      // true
console.log(ada.submit("sunshine", false)); // false
console.log(ada.tally());                   // 8
```

Inside a method, use `this` to refer to the current object. In
`this.name = name`, the left side is a field and the right side is the
initializer parameter. Give each field a default or assign it at the
start of `init`, in field order. Use constants, parameters or record
construction for these initial values. Don't call methods on `this`
during initialization.

A method like `record` that returns no value can omit `-> Unit`.
Members are public by default. `private` keeps `record` and `total` out
of the public API.

### Look at the same player through an interface

In Meta, construct a player with `Player("Ada")`. Assign it to a variable
of type `Scored` to limit which operations are available there.

```meta
export func scoreboard() -> Int32 {
    let player = Player("Ada")
    let row: Scored = player
    player.submit("moon", true)
    return row.tally()
}
```

```js
console.log(game.scoreboard()); // 8
```

`sameIdentity(row, player)` is `true`. The assignment preserves the object.
You can read `row.name` and call `row.tally()`. You can't call `row.submit`
because `Scored` doesn't declare it. There are no downcasts.

A class may implement several interfaces. A `var` field can satisfy a
`let` requirement. Methods must be public and match the required types.
Use `override` only for an inherited host method. See [native
bindings](bindings.md) for extending an `external open` class.

> **Try it.** Submit `"sun"` without a bonus through `player` just before
> the return. Predict what `row.tally()` will report. Now change the
> receiver of the new call to `row` and check the diagnostic.

## Write a function that works with several types

Suppose you want the first item of a list, with a fallback when the list
is empty. The algorithm is the same for words and scores. Give the
element type a name, `T`, and put it in angle brackets after the function
name.

```meta
func firstOr<T>(items: List<T>, fallback: T) -> T {
    return items.getOrNull(0) ?? fallback
}

export func firstWord() -> String {
    return firstOr(listOf("moon", "sun"), "Pass")
}

export func firstScore() -> Int32 {
    return firstOr<Int32>(listOf<Int32>(), 0)
}
```

```js
console.log(game.firstWord());  // moon
console.log(game.firstScore()); // 0
```

In the first call, Meta infers `String` for `T`. In the second, we supply
`Int32` explicitly. The list element, fallback and return value must agree
on one type. The expected return type can also help inference.

### Return the winning player

A function taking two `Scored` arguments could compare their totals, but
returning a `Scored` would hide `submit`. Use `T: Scored` to require the
operations you need while preserving the caller's type.

```meta
func leader<T: Scored>(a: T, b: T) -> T {
    if b.tally() > a.tally() { return b }
    return a
}

export func finalRound() -> Player {
    let ada = Player("Ada")
    let lin = Player("Lin")
    ada.submit("moon", false)
    lin.submit("sun", true)

    let winner = leader(ada, lin)
    winner.submit("star", false)
    return winner
}
```

```js
const winner = game.finalRound();
console.log(winner.name, winner.tally()); // Lin 10
```

Lin leads six to four and earns four more points. Since both arguments
are players, `winner` is a `Player`. A tie goes to the first argument.

> **Try it.** Give Ada a double score for `"moon"`. The winner should
> now be Ada with twelve points. Then make the starting scores equal
> and check the tie rule.

Structs, classes and interfaces can also declare type parameters. Their
methods can use those parameters. Only top-level functions can introduce
a bound, with one interface per parameter. Type arguments are invariant,
so a `List<Player>` doesn't automatically become a `List<Scored>`.

## Pass a rule as a value

A function type lists its inputs and result. A closure can use names from the
scope where you create it.

```meta
func accepts(word: String, rule: (String) -> Bool) -> Bool {
    return rule(word)
}

export func meetsMinimum(word: String, minimum: Int32) -> Bool {
    return accepts(word) { candidate in candidate.scalarCount >= minimum }
}
```

The last argument can follow the closing parenthesis. If it is the only
argument, you can omit the parentheses. In a control-flow condition, put the
closure inside the call parentheses so the final braces start the body.
A single expression can supply the return value. Write explicit returns in
a longer body. A closure's `return` exits only that closure.

```js
console.log(game.meetsMinimum("sun", 3)) // true
console.log(game.meetsMinimum("sun", 4)) // false
```

You can store a function, return it, pass a concrete top-level function like
`points` by name, or accept a function from a host. Function values take
positional arguments. When there is no expected type, annotate the parameters
as in `let add = { (a: Int32, b: Int32) in a + b }`. Use `Unit` for a
callback with no result. The type `(() -> Int32)?` makes the callback
optional. The type `() -> Int32?` makes its result optional.

### Share a variable or save its current value

```meta
export func makeCounter(start: Int32) -> () -> Int32 {
    var count = start
    return {
        count += 1
        return count
    }
}
```

```js
const next = game.makeCounter(10)
console.log(next(), next()) // 11 12
```

An implicit capture of a `var` shares the variable with the enclosing scope
and other closures. Explicit captures like `[count]` or `[initial = count]`
create immutable bindings. Their expressions run once, from left to right,
in the enclosing scope when you create the closure. Capturing a reference
keeps the same object. A read-only list still observes later mutations.

### Avoid keeping a receiver alive

An escaping callback can outlive the object that registered it. Use a weak
capture to let the receiver go away while the host still holds the callback.
Here is an excerpt from the [button fixture](../tests/fixtures/Closures.meta).

```meta
button.setOnClick { [weak this, foo = someTempVariable] in
    if let this {
        this.doSomething(with: foo)
    }
}
```

Inside the closure, `this` is nullable. The shorthand `if let this` reads it
once and binds a strong reference for the successful branch. Outside that
branch it is nullable again. The same shorthand works with named optionals.
Use `[weak target = listener]` to rename a weak capture. Only classes and
interfaces, including their optional forms, can be captured weakly.
A separate strong capture of the same object can still keep it alive.
See [native callbacks](bindings.md#escaping-callbacks) for host requirements.

## Run the game from Swift

With a Swift 6 toolchain, generate Swift from the same `Words.meta`.

```sh
target/debug/metac Words.meta -t swift -o generated/words-demo
```

Save this Swift code as `generated/words-demo/main.swift`. If you've only
written the first function, use just the first line. The other lines use
the completed game.

```swift
print(points("moon")) // 4
print(roundTotal(listOf("moon", "", "sun", "sunshine", "moon"))) // 11
let player = Player(name: "Ada")
print(player.submit("moon", true)) // true
print(player.tally()) // 8
let winner = finalRound()
print(winner.name, winner.tally()) // Lin 10
```

```sh
swiftc generated/words-demo/Words.swift generated/words-demo/main.swift \
    -o generated/words-demo/play
generated/words-demo/play
```

Notice that the Swift initializer takes a label and the functions and
methods take positional arguments. To use the game in an existing project,
add `Words.swift` to your target and call the exported API from your own
entry point.

## Wait for a score

For this standalone example, save the following as `Scores.meta`. Import
`Concurrency` to start independent tasks. Plain `async` functions and
`await` work without this import.

```meta
import Concurrency

export async func combined(
    first: String,
    second: String,
    score: async (String) -> Int32
) -> Int32 {
    let a = launch { await score(first) }
    let b: Task<Int32> = launch { await score(second) }
    return await a.value() + await b.value()
}
```

Generate the JS module and pass an async function from the host.

```js
import { combined } from "./generated/Scores.mjs";
console.log(await combined("sun", "moon", async word => Array.from(word).length)); // 7
```

Both operations are scheduled before the first wait. `launch` returns a
handle immediately. Its body runs once, outside the current synchronous
call stack. Dropping the handle lets the work continue. Any number of
waiters can call `await task.value()` and observe the same result, including
the same object for reference results. Use `Task<Unit>` when the operation
has no result. There is no cancellation API.

Every async call requires its own `await`, even in a return expression.
Use `(await fetch()).name` to access a member of the result. An async
function or closure can call synchronous functions normally. Closures
inherit async from an expected function type. Without one, write
`let load = async { id: String in await fetch(id) }`. A nested synchronous
closure cannot suspend. Initializers, inline functions, operator methods
and implicit iteration calls must be synchronous.

A suspension lets other work run. Recheck mutable state after waiting.
To let a page disappear during a request, capture the service separately
and unwrap the weak receiver after the wait.

```meta
launch { [weak this, service = this.service] in
    let result = await service.load()
    if let this {
        this.render(result)
    }
}
```

Use `Result<T, E>` for recoverable failures. For a complete example with
native overrides, weak captures and error handling, see
[Async.meta](../tests/fixtures/Async.meta). See [async bindings](bindings.md#async-bindings)
for Swift compiler flags and the host's scheduling responsibilities.

## Split the game into files

Move `Problem`, `checkPlay` and `message` into a sibling file called
`Rules.meta`. Add `import "Rules.meta"` next to `import Collections` in
`Words.meta`. Compile just `Words.meta` as before. Both files share one
namespace, so `checkPlay` can still call `makePlay` and `Player` can still
call `checkPlay`. Each source file loads once.

A quoted `.meta` path is relative to the importing file. An unquoted module
name selects an embedded library. Use `export` to expose declarations to
the host. A public signature can mention core types, type parameters, host
types and other exported types. For example, exporting `checkPlay` also
requires exporting `Problem`.

## Details to keep handy

### Source and expressions

- Save files as UTF-8. Start identifiers with an ASCII letter or underscore,
  then use ASCII letters, digits or underscores. The compiler reserves `_`
  and the prefixes `__meta` and `MetaRuntime`.
- Use `//` for a line comment and `/* ... */` for a non-nesting block
  comment. Semicolons are optional. Start a return expression on the same
  line as `return`. The compiler checks return paths and unreachable code.
- Use `=` for assignment. The shorthand forms `+=`, `-=`, `*=`, `/=` and
  `%=` require a mutable local or a field on a stable receiver such as
  `this.total`.

### Numbers and conversions

An integer literal defaults to `Int32` and a decimal literal defaults to
`Float64`. Use `UInt8` for a byte and `Float32` for single precision. All
four names are built in. If older code uses `UInt8` or `Float32` for a
top-level declaration or type parameter, rename it before compiling.

For example, convert a color channel to a value between zero and one.

```meta
export func intensity(channel: UInt8) -> Float32 {
    return Float32(channel) / 255
}

export func byteAfter(n: Int32) -> UInt8 {
    let b = UInt8(n)
    return b + 1
}
```

In `intensity`, the left operand gives `255` the type `Float32`. Every
`Float32` operation rounds to single precision. Widening the result with
`Float64` preserves the rounded value. For example, adding one to
`16777216` in single precision leaves it unchanged.

A `UInt8` literal must fit in 0 through 255. Explicitly converting an
`Int32` with `UInt8(n)` keeps the low eight bits, so `UInt8(-1)` is 255
and `UInt8(256)` is zero. In `byteAfter(-1)`, adding one wraps to zero.
Use `Int32(b)` to widen a byte. Integer conversions accept only integers.
Both floating-point conversions accept any numeric type.

Integer addition, subtraction and multiplication wrap. `Int32` also supports
wrapping negation. Integer division truncates toward zero, the remainder
has the dividend's sign, and a zero divisor traps. Dividing the minimum
`Int32` by `-1` wraps back to that minimum. Floating-point serialization
and NaN payloads can differ between hosts.

### Function overloading

Top-level functions, instance methods, interface requirements and class
initializers may share a name when they have different parameter types or
arities. The parameter names can be identical.

```meta
export func describe(value: Int32) -> String { return "integer" }
export func describe(value: String) -> String { return "text" }

export class Counter {
    let count: Int32

    init(value: Int32) { this.count = value }
    init(value: Bool) { this.count = 0 }

    func read(key: Int32) -> Int32 { return this.count + key }
    func read(key: String) -> Int32 { return this.count }
}

func sample() -> String {
    let counter = Counter(value: 42)
    let n = counter.read(key: "count")
    let format: (Int32) -> String = describe
    return format(n)
}
```

Meta selects a declaration from the static argument types. The same
conversion rules apply as for [operators](#operator-overloading). A better
match must win on at least one argument and lose on none. If the conversion
ranks tie, a concrete function wins over a generic function. Explicit type
arguments select a generic declaration. The compiler checks `await` after
selecting the overload.

Labels are optional and must match when supplied. Changing just the labels,
result type or `async` modifier cannot define another overload. Ambiguous
calls such as `read(null)` with two unrelated optional inputs need a typed
argument. When passing an overloaded top-level function as a value, supply
an expected function type as in `sample` above.

Each initializer must initialize all fields and satisfy any `super`
requirements independently. Meta structs retain their memberwise initializer.
See [Overloads.meta](../tests/fixtures/Overloads.meta) for a complete example
and [host overloads](bindings.md#exporting-overloads) for JavaScript names.

### Operator overloading

Use `@operator` on a synchronous instance method. Operator methods can share
a name and can still be called by name. Reads and writes are independent.
A document can accept both keys and indices, and accept several types of
values at the same key.

```meta
interface Document {
    @operator("[]") func field(key: String) -> Document
    @operator("[]") func element(index: Int32) -> Document
    @operator("[]=") func putText(key: String, value: String)
    @operator("[]=") func putInteger(key: String, value: Int32)
    @operator("[]=") func replace(index: Int32, value: Document)
}

func update(doc: Document, item: Document) {
    doc["items"][0] = item
    let first = doc["items"][0]
    first["name"] = "Meta"
    first["count"] = 42
}
```

Here `doc["items"][0] = item` calls `doc.field("items").replace(0, item)`.
It never reads the old item. The receiver, key and assigned value are
evaluated once each, in that order. `doc["0"]` and `doc[0]` call different
methods even on JavaScript.

| Spelling | Explicit parameters | Result |
| --- | --- | --- |
| `@operator("[]")` | Key or index | A value |
| `@operator("[]=")` | Key or index, then assigned value | `Unit` |
| `@operator("-")` for negation | None | A value |
| `@operator("+")`, `"-"`, `"*"`, `"/"`, `"%"` | Right operand | A value |

Binary operators use the left operand as the receiver. There is no search
on the right operand. Precedence and built-in arithmetic are unchanged.
For example, [Operators.meta](../tests/fixtures/Operators.meta) defines
`v * 2` as scaling a vector and `v * w` as a dot product. It also implements
a small document model. Comparison, equality, short-circuit operators and
compound assignments have no overloads. Write `v = v + w` for an update.

Meta chooses a method at compile time from the accessible bindings on the
receiver's static type. Implementations and native overrides inherit the
binding on the requirement or base method. Parameter types are specialized
before matching. Labels, return types and declaration order never break ties.

- An exact match wins over an upcast, which wins over optional promotion.
  Integer literals prefer `Int32` when they fit and decimal literals prefer
  `Float64`. Other numeric types can match a literal in range. Variables
  require explicit numeric conversions.
- A setter must match both arguments. A candidate beats another only when it
  is at least as good for both and better for one. If each wins on a
  different argument, use an explicit type or call the method by name.
- If syntax such as `.ok(value)` needs context, the compiler tries the
  possible parameter types. Multiple equally good matches are an error.

### Work with vectors

The [SIMD module](simd.md) overloads `*` for two common operations. A scalar
on the right scales every lane. A vector on the right multiplies matching
lanes. Use `dot` to reduce the products to a single number.

```meta
import SIMD

export func advance(position: Float64x2, velocity: Float64x2, dt: Float64) -> Float64x2 {
    return position + velocity * dt
}
```

Starting at `Float64x2(1, 2)` with velocity `Float64x2(4, -2)`, a half-second
step gives `Float64x2(3, 1)`. Read its second lane with `.y` or `[1]`.

### Collections and custom types

To migrate a custom collection, add `@operator("[]")` to its reader and
`@operator("[]=")` to its writer. The names `get` and `set` alone no longer
enable subscripts. Existing calls to these methods by name still work.
[Collections.meta](../stdlib/Collections.meta) declares readers on `List`
and `Map`, and adds writers on `MutableList` and `MutableMap`. A read-only
view sees changes through another reference but cannot write through `[]`.

Iteration still calls `iterator()` once, then `hasNext() -> Bool` before
each `next() -> T`.

See [Interfaces.meta](../tests/fixtures/Interfaces.meta) for a generic
type that supports all three operations without importing collections.
[Cells.meta](../tests/fixtures/Cells.meta) shows how an interface can refine
another by adding requirements. Inherited requirements can't be redeclared.
The compiler rejects cycles and ambiguous specializations.

### Current limits and host behavior

- Variadic external functions cannot be overloaded. Meta has no
  method-specific type parameters, reflection or cross-language exceptions.
- Closure literals are unavailable in inline bodies and field initializers.
  You can pass a closure to an inline function and call inline functions
  inside a closure. Wrap a method or generic call in a closure when passing
  it as a value. Closures cannot call `super`.
- An `inline` function must return one expression or forward one `Unit`
  call, including a subscript write. Recursive and virtual inlining and
  expansion that exposes private members are rejected.
  [Geometry.meta](../tests/fixtures/Geometry.meta) uses an inline helper with
  a native Swift type.
- JavaScript erases interfaces and emits their TypeScript declarations.
  Exported boundaries check basic scalars and records without deeply
  validating generic arguments, interfaces or host objects. A read-only
  type doesn't freeze an object.
- Swift uses class-bound protocols with primary associated types and
  `any` existentials. A Swift-targeted interface can refine one generic
  parent by forwarding each type parameter exactly once, plus non-generic
  parents.
- `--check` validates Meta and the selected binding syntax. Build and run
  each host to verify imports, availability and signatures. The host owns
  external lifetimes, thread affinity and reentrancy. Meta doesn't prove
  memory or thread safety. Avoid relying on finalizer timing or the order
  of independently scheduled events.
