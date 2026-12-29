# Streamark

One incremental Markdown parser, two native renderers. [Streamark.meta](meta/Streamark.meta)
recognizes blocks and [Inline.meta](meta/Inline.meta) emits typed patches. The
[Web player](web/player.mjs) uses DOM nodes and the [macOS host](swift/Sources/StreamarkApp/App.swift)
writes attributed text into TextKit. Neither host parses Markdown or serializes
patches. No host bindings or network service are needed by the parser.

## Try it

From the repository root, regenerate both targets after editing Meta code.

```sh
./examples/streamark/build.sh
python3 -m http.server 8769 --bind 127.0.0.1 --directory examples/streamark/web
```

Open [the web demo](http://127.0.0.1:8769/). Switch from **Source** to **Patches**
while the link arrives. **Edit** lets you paste a response, then **Run** starts
a new stream. The log keeps the last 300 patches.

On macOS 14 or later with Swift 6, run the native app from the checkout.

```sh
swift run --package-path examples/streamark/swift -c release
```

Edit the left pane and press **Replay**. Both demos read the
[language tour](../../docs/language-tour.md) through the relative symlink
`web/language-tour.md`. The web player previews the opening lines on load.
Playback uses an 80 ms interval. Each tick feeds four Unicode scalars at 1×
and doubles the chunk size at each speed setting, up to 16× on the web
and 8× on macOS. Relative links open the corresponding sections or files
on GitHub.

The [website](../../website/README.md) uses the same player and pauses its
timer while the demo is offscreen.

## Consume a stream

Create one parser per response. Pass decoded text in order. Chunks can split a
delimiter, a CRLF pair or a grapheme cluster. Each string must contain complete
Unicode scalars. For a byte stream, use a streaming decoder before calling `feed`.

Both methods return a snapshot of the new patches. Meta's `List<Patch>` becomes
a JavaScript array (typed as `ReadonlyArray<Patch>`) and a Swift `[Patch]`.
You can retain each batch while the parser continues working.

```js
import { StreamParser } from "./gen/Streamark.mjs"

const parser = new StreamParser()
for (const chunk of ["[Me", "ta]", "(https://meta.cy4n.dev/)"]) {
  for (const patch of parser.feed(chunk)) console.log(patch)
}
for (const patch of parser.finish()) console.log(patch)
```

```swift
let parser = StreamParser()
for chunk in ["[Me", "ta]", "(https://meta.cy4n.dev/)"] {
    for patch in parser.feed(chunk) { print(patch) }
}
for patch in parser.finish() { print(patch) }
```

| Input | Patch sequence |
| --- | --- |
| `[Me` | Begin paragraph, append plain “Me” |
| `ta]` | Append plain “ta” |
| `(https://meta.cy4n.dev/)` | Replace the last two runs with one link labeled “Meta” |
| `finish()` | End paragraph |

Only the open block can change. Apply patches in order and retain run boundaries
until `endBlock`. A `replaceTail` count measures previously emitted runs, even
when adjacent runs share a style. The web player appends those runs to one
text node and remembers each run's starting offset. That lets it replace a
provisional link label without removing earlier text in the same span.
The host discards these offsets at `endBlock`. Repeated `finish()` and later
calls to `feed` return empty batches.

## Dialect

Streamark is a small, explicitly streaming dialect.

- Empty lines close paragraphs. Ordinary continuation lines join with one
  space. LF, CRLF and CR are accepted. Block markers start at column zero.
- Use `# ` through `###### ` for headings and a line containing only `---` for
  a divider. Consecutive lines prefixed with `>` form one quotation, with a
  space between lines. Each list item is a separate block.
  Use `- `, `+ `, `* ` or up to nine digits followed by a period and a space.
- Three backticks open a code block. The opening line supplies a short info
  string. A line of exactly three backticks closes it. The body streams
  literally with normalized line endings, including the newline before a
  closing fence. End of stream also closes an unfinished block.
- `**`, `*`, `~~` and single backticks toggle bold, italic, strikethrough and
  code. Code suppresses other markers. A backslash escapes inline delimiters.
  An unfinished style lasts to the end of the block.
- Links and images take a single-line plain label (up to 512 scalars) and a
  destination without spaces or parentheses (up to 2,048 scalars). Labels
  appear immediately. Incomplete links revert to source text. Both hosts
  display images as alt text and only open HTTP(S) links on user action.
- There is no reference lookup, Setext heading, nested list, table, or raw
  HTML rendering. The parser never revisits a completed block.

## Verify

```sh
node tests/streamark/check.mjs
node tests/streamark/check.mjs --bench
```

The [test driver](../../tests/streamark/check.mjs) covers the full tour,
[short sample](../../tests/streamark/short.md), expected documents,
one-scalar feeds, every two-way split of short cases, seeded partitions, and
whole inputs. It retains batches until the stream ends to check that later writes
leave earlier results intact. It compares every patch batch to the [optimized Swift runner](../../tests/streamark/main.swift)
for matching chunks. Across different partitions, adjacent runs of the same
style are coalesced for document comparison. Only the test harness uses JSON.

See [Language and standard library notes](language-notes.md) for measurements,
implementation constraints and proposed changes.
