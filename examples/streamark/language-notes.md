# Language and standard library notes from Streamark

This example was migrated from the compiler at `d454888` to `b181c95`.
The original observations and reproductions predate the rename and are in
commit `aa286db`.

## Unicode scalar traversal — resolved

[StreamParser.feed](meta/Streamark.meta) walks each input once.

```meta
for scalar in chunk {
    let c = scalar.string
    // Process the delimiter or pass c to the current block.
}
```

[String](../../stdlib/Core.meta) now implements `Traversable<UnicodeScalar>`.
Swift iterates `chunk.unicodeScalars` and JS uses native string iteration.
The parser no longer recursively splits large chunks or asks for each scalar
by its offset. The block marker check reads the first scalar with
`p[p.startIndex]` after ruling out an empty prefix. Input chunks can end
between scalars in the same grapheme cluster.

### Local JS measurements

`node tests/streamark/check.mjs --bench` repeats the [short sample](../../tests/streamark/short.md) and
times parsing through `finish()`. These are medians of seven runs in milliseconds
on Apple Silicon with Node.js 26.3.0. Both versions used the same harness.
Each row compares feeding 32 scalars at a time with feeding the whole input
in one call. Timings exclude input preparation and rendering.

| Scalars | Previous, 32 | Current, 32 | Previous, whole | Current, whole |
| ---: | ---: | ---: | ---: | ---: |
| 131,072 | 27.29 | 5.37 | 64.44 | 4.08 |

The comparison includes changes to both the compiler and the example.
The current scanner does linear work for either input shape. The old
divide-and-slice workaround added O(n log n) work to a single large feed.

## Native patch arrays — resolved

[InlineWriter](meta/Inline.meta) accumulates patches in a `MutableList<Patch>`.
Draining takes an immutable `List<Patch>` snapshot with `toList()` before
clearing the writer's buffer. Swift can share array storage until mutation.
JS copies the array. The [Web](web/main.mjs) and
[Swift](swift/Sources/StreamarkApp/App.swift) renderers iterate the returned
arrays directly. The test hosts delay reading all batches until after
`finish()` to detect any accidental aliasing.

`TextRun` is a Meta `data class`. Its fields, including the link or image
target, travel with each patch. Rollback counts still measure runs so that
DOM nodes and TextKit offsets can be managed independently.

## Initializing parser state — open

Both field initializers below still produce `initializers require constants,
parameters or value construction` when checked individually with
`metac --target js --check`.

```meta
import Collections

class Writer {}

class Parser {
    private let writer: Writer = Writer()
    private let items: MutableList<String> = mutableListOf<String>()
}
```

The [initializer checker](../../crates/meta-sema/src/check.rs) permits pure
data construction but restricts calls that could run arbitrary code around
host initialization. To keep the public zero-argument constructor,
`StreamParser.writer()` still creates the writer on demand and passes in the
empty mutable list. A more permissive rule for independent initializers on
plain Meta classes could remove that optional state.

## Building text — partially resolved

The [JS implementation](../../backends/javascript/src/runtime/text.mjs) now
counts UTF-8 bytes directly, avoiding the previous `TextEncoder` allocation.
Counting still walks the string. Checking the entire buffer on each append
would repeat that work. There is no dedicated incremental builder yet.

The writer flushes after 256 literal writes and at style and chunk boundaries.
It caps link labels and destinations separately at 512 and 2,048 scalars.
A builder supporting scalar append, running lengths and drain would simplify
those counters and avoid repeated concatenation.
