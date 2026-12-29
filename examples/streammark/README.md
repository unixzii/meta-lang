# Streammark

One incremental Markdown parser, two native renderers. [Streammark.meta](meta/Streammark.meta)
recognizes blocks and [Inline.meta](meta/Inline.meta) emits typed patches. The
[Web host](web/main.mjs) uses DOM nodes and the [macOS host](swift/Sources/StreammarkApp/App.swift)
writes attributed text into TextKit. Neither host parses Markdown or serializes
patches. No host bindings or network service are needed by the parser.

## Try it

From the repository root, regenerate both targets after editing Meta code.

```sh
./examples/streammark/build.sh
python3 -m http.server 8769 --bind 127.0.0.1 --directory examples/streammark/web
```

Open [the web demo](http://127.0.0.1:8769/). Switch from **Source** to **Patches**
while the link arrives. **Edit** lets you paste a response, then **Run** starts
a new stream. The log keeps the last 300 patches.

On macOS 14 or later with Swift 6, run the native app from the checkout.

```sh
swift run --package-path examples/streammark/swift -c release
```

Edit the left pane and press **Replay**. Both demos play the same [sample](web/sample.md)
four Unicode scalars at a time. The speed button cycles through 1×, 2× and 4×.

## Consume a stream

Create one parser per response. Pass decoded text in order. Chunks can split a
delimiter, a CRLF pair or a grapheme cluster. Each string must contain complete
Unicode scalars. For a byte stream, use a streaming decoder before calling `feed`.

```js
import { StreamParser } from "./gen/Streammark.mjs"

const parser = new StreamParser()
for (const chunk of ["[Me", "ta]", "(https://meta.cy4n.dev/)"]) {
  const batch = parser.feed(chunk)
  for (let i = 0; i < batch.size; i++) console.log(batch.get(i))
}
const last = parser.finish()
for (let i = 0; i < last.size; i++) console.log(last.get(i))
```

```swift
let parser = StreamParser()
for chunk in ["[Me", "ta]", "(https://meta.cy4n.dev/)"] {
    let batch = parser.feed(chunk)
    for i in 0..<batch.size { print(batch.get(i)) }
}
let last = parser.finish()
for i in 0..<last.size { print(last.get(i)) }
```

| Input | Patch sequence |
| --- | --- |
| `[Me` | Begin paragraph, append plain “Me” |
| `ta]` | Append plain “ta” |
| `(https://meta.cy4n.dev/)` | Replace the last two runs with one link labeled “Meta” |
| `finish()` | End paragraph |

Only the open block can change. Apply patches in order and retain run boundaries
until `endBlock`. A `replaceTail` count measures previously emitted runs, even
when adjacent runs share a style. The host can discard this bookkeeping at
`endBlock`. Repeated `finish()` and later calls to `feed` return empty batches.

## Dialect

Streammark is a small, explicitly streaming dialect.

- Empty lines close paragraphs. Ordinary continuation lines join with one
  space. LF, CRLF and CR are accepted. Block markers start at column zero.
- Use `# ` through `###### ` for headings, `>` for a one-line quotation, and a
  line containing only `---` for a divider. Each list item is a separate block.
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
node tests/streammark/check.mjs
node tests/streammark/check.mjs --bench
```

The [test driver](../../tests/streammark/check.mjs) checks expected documents,
one-scalar feeds, every two-way split of short cases, seeded partitions, and
whole inputs. It compares every patch batch to the [optimized Swift runner](../../tests/streammark/main.swift)
for matching chunks. Across different partitions, adjacent runs of the same
style are coalesced for document comparison. Only the test harness uses JSON.

See [Language and standard library notes](language-notes.md) for measurements,
implementation constraints and proposed changes.
