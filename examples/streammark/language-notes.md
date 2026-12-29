# Language and standard library notes from Streammark

These observations cover the JS and Swift backends used by this example.
The workarounds live in the example. The proposals below are open design
questions for Meta.

## 1. Sequential Unicode scalar access

The first priority for this parser is a scalar iterator. A natural loop in
Meta has quadratic cost on a long string, even with the count hoisted.

```meta
export func walk(s: String) -> Int32 {
    let end = s.scalarCount
    var i = 0
    var count = 0
    while i < end {
        if s.sliceScalars(i, i + 1) == "a" { count += 1 }
        i += 1
    }
    return count
}
```

[JS slicing](../../backends/javascript/src/runtime/text.mjs) materializes
`Array.from(value)` for each slice. [Swift slicing](../../backends/swift/src/runtime/Text.swift)
checks `unicodeScalars.count` and advances from the start for each index.
A cursor could advance once per scalar with the same semantics on both
targets. It should preserve decomposed text and allow splitting a grapheme
cluster. An integer scalar value would also let scanners recognize ASCII
punctuation without making one string per scalar.

Local diagnostic on Apple Silicon, Node.js 26.3.0. Compile `walk` for JS,
call it with `"a".repeat(n)`, and time seven runs with `performance.now()`.
The second column of timings uses a new `StreamParser().feed` on the same
single chunk. Values are medians in milliseconds. The two operations do
different work, so the useful comparison is how each grows with input size.

| ASCII scalars | Simple walk | Streammark feed |
| ---: | ---: | ---: |
| 2,048 | 10.08 | 0.64 |
| 4,096 | 39.62 | 1.33 |
| 8,192 | 152.00 | 2.69 |
| 16,384 | 622.96 | 5.07 |

[StreamParser.scan](meta/Streammark.meta) halves large chunks before walking
leaves of at most 64 scalars. The split costs O(n log n) for one large chunk.
For bounded input chunks the cumulative scan is linear in the stream length.
A cursor would remove this split and the extra allocations.

A separate measurement, `node tests/streammark/check.mjs --bench`, repeats the
multilingual sample in 32-scalar chunks. A local run took 4.68, 8.81, 18.36 and
26.67 ms for 16, 32, 64 and 128 Ki scalars respectively. These JS parser timings
exclude rendering, input decoding and building the chunks. They are indicative,
not a performance threshold.

## 2. Initializing parser state

Both declarations below produce `initializers require constants, parameters or
value construction` when checked individually with `metac --target js --check`.

```meta
import Collections

class Writer {}

export class Parser {
    private let writer: Writer = Writer()
    private var items: List<Int32> = listOf<Int32>()
}
```

[StreamParser.writer()](meta/Streammark.meta) lazily constructs the writer
and passes an empty list into its initializer. This introduces a nullable
field and repeated checks even though every parser needs a writer.
Consider allowing construction of independent objects and empty collections
in field initializers when no partially initialized receiver can escape.

## 3. Generated collections at the host boundary

Meta code can iterate a `List<Patch>` with `for`. The generated JavaScript
list has `iterator()` but no `Symbol.iterator`. Swift reports
`for-in loop requires 'List<Patch>' to conform to 'Sequence'`.
The two hosts use `size` and `get` to consume each batch.

Consider emitting the native iteration protocols, including TypeScript
iterator declarations. Define snapshot behavior consistently with Meta's
existing list iterator. This would allow the natural host loops below.

```js
for (const patch of parser.feed(chunk)) render(patch)
```

```swift
for patch in parser.feed(chunk) { render(patch) }
```

## 4. Building and measuring text

There is no incremental string builder in the current standard library.
Using `buffer.utf8Count` as a flush condition after every append generated
`new TextEncoder().encode(buffer).length` on each character in JS. The
[inline writer](meta/Inline.meta) counts writes instead and flushes after
256 writes or at a style or chunk boundary. Link labels and destinations
have independent scalar limits. Consider a builder with cheap scalar append,
a running length and a drain operation.

For the public patch API we deliberately avoided character offsets. Meta
counts scalars, JavaScript text offsets use UTF-16, and Swift String indices
usually advance by grapheme cluster. The hosts track run boundaries in their
own representation. This also works for a link immediately after `👩‍💻`,
which spans three scalars and five UTF-16 code units.
