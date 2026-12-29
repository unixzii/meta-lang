# One parser, use everywhere

Streamark turns a stream of **unfinished Markdown** into native text. Try pausing in the middle of a *word* or a [link to Meta](https://meta.cy4n.dev/).

> Each update touches only the open block.

## From source to screen

1. Feed a chunk of Unicode text.
2. Apply the new patches in order.
3. Call `finish()` when the stream closes.

```swift
let parser = StreamParser()
for try await chunk in response {
    render(parser.feed(chunk))
}
render(parser.finish())
```

---

- ~~Rebuild the document~~
- Append text as it arrives
- Keep completed blocks intact

Try editing the source in **中文**, 日本語 or 👩‍💻.
