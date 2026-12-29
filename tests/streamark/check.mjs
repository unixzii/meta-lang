import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { mkdtempSync, readFileSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { StreamParser } from "../../examples/streamark/web/gen/Streamark.mjs"

const root = fileURLToPath(new URL("../../", import.meta.url))
const sample = readFileSync(join(root, "tests/streamark/short.md"), "utf8")
const tour = readFileSync(join(root, "examples/streamark/web/language-tour.md"), "utf8")
assert.equal(tour, readFileSync(join(root, "docs/language-tour.md"), "utf8"))
const kinds = { paragraph: "p", divider: "hr", heading: "h", listItem: "item:", quote: "quote", code: "code:" }

function runInfo(r) {
  const style = (r.bold ? "B" : "") + (r.italic ? "I" : "") + (r.strike ? "S" : "") + (r.code ? "C" : "")
  const target = { none: "", link: "@", image: "!" }[r.target.tag] + (r.target.value ?? "")
  return [style + target, r.text]
}

function trace(batch) {
  return batch.map(p => {
    switch (p.tag) {
      case "beginBlock": return ["begin", kinds[p.value.tag] + (p.value.value ?? "")]
      case "appendText": return ["add", ...runInfo(p.value)]
      case "replaceTail": return ["replace", String(p.count), ...runInfo(p.run)]
      case "endBlock": return ["end"]
      default: assert.fail(p.tag)
    }
  })
}

function parse(chunks) {
  const parser = new StreamParser()
  // Hold the actual results across drains to catch accidental buffer reuse.
  const batches = chunks.map(chunk => parser.feed(chunk))
  batches.push(parser.finish())
  assert.equal(parser.finish().length, 0)
  assert.equal(parser.feed("ignored").length, 0)
  return batches.map(trace)
}

// Enforce the patch contract before coalescing adjacent equivalent runs.
function documentOf(batches) {
  const blocks = []
  let active = null
  for (const [op, ...args] of batches.flat()) {
    if (op === "begin") {
      assert.equal(active, null)
      active = args
      continue
    }
    assert.ok(active)
    if (op === "end") {
      const [kind, ...runs] = active
      const block = [kind]
      for (const [style, text] of runs) {
        if (block.length > 1 && block.at(-1)[0] === style) block.at(-1)[1] += text
        else block.push([style, text])
      }
      blocks.push(block)
      active = null
    } else {
      if (op === "replace") {
        const n = Number(args.shift())
        assert.ok(n > 0 && n < active.length)
        active.length -= n
      }
      active.push(args)
    }
  }
  assert.equal(active, null)
  return blocks
}

const cases = [
  ["", []],
  ["# Hi\r\n\r\n1. A\r2. B\n> C\n---\n- D", [
    ["h1", ["", "Hi"]], ["item:1.", ["", "A"]], ["item:2.", ["", "B"]],
    ["quote", ["", "C"]], ["hr"], ["item:-", ["", "D"]]
  ]],
  ["a\nb\n\n## C\n---", [["p", ["", "a b"]], ["h2", ["", "C"]], ["hr"]]],
  ["before\n> **Try\r\n> it.**\n>again\nafter", [
    ["p", ["", "before"]], ["quote", ["B", "Try it."], ["", " again"]], ["p", ["", "after"]]
  ]],
  ["> first\n\n> second\n> line\n# End", [
    ["quote", ["", "first"]], ["quote", ["", "second line"]], ["h1", ["", "End"]]
  ]],
  ["> a\n>b\n> c", [["quote", ["", "a b c"]]]],
  ["**Hi *there*** ~~x~~ `**`", [["p", ["B", "Hi "], ["BI", "there"], ["", " "], ["S", "x"], ["", " "], ["C", "**"]]]],
  ["👩‍💻e\u0301[中文](https://a)![alt](pic)", [["p", ["", "👩‍💻e\u0301"], ["@https://a", "中文"], ["!pic", "alt"]]]],
  ["```js\r\n**x**\n``\n```x\n```", [["code:js", ["", "**x**\n``\n```x\n"]]]],
  ["```\nunfinished", [["code:", ["", "unfinished"]]]],
  ["a **bold", [["p", ["", "a "], ["B", "bold"]]]],
  ["\\*literal\\* \\`", [["p", ["", "*literal* `"]]]],
  ...["[test", "[test]", "![x](foo", "[x]()", "[test](", "42.", "---x", "####### a", "a!", "~"].map(s => [s, [["p", ["", s]]]]),
  ["[a](url) and [b](url)", [["p", ["@url", "a"], ["", " and "], ["@url", "b"]]]],
  ["a [broken\nnext", [["p", ["", "a [broken next"]]]],
  ["\r\n```js\r\n\r\n```\r\n# End", [["code:js", ["", "\n"]], ["h1", ["", "End"]]]],
  ["![](pic)", [["p", ["!pic", ""]]]],
  [sample], [tour],
  ...["[" + "a".repeat(520) + "](x)", "[👩](https://" + "x".repeat(2200) + ")"].map(s => [s, [["p", ["", s]]]])
]

assert.deepEqual(parse(["**bo", "ld**"])[0], [["begin", "p"], ["add", "B", "bo"]])
assert.deepEqual(parse(["[a", "b]", "(url)"])[2], [["replace", "2", "@url", "ab"]])
assert.deepEqual(parse(["```js\n", "x"])[1], [["add", "", "x"]])

let seed = 42
function split(text) {
  const chars = Array.from(text)
  const chunks = []
  for (let i = 0; i < chars.length;) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    const n = 1 + seed % 23
    chunks.push(chars.slice(i, i + n).join(""))
    i += n
  }
  return chunks
}

const inputs = []
const expected = []
for (const [source, golden] of cases) {
  const reference = golden ?? documentOf(parse([source]))
  const chars = Array.from(source)
  const variants = [[source], chars, ...Array.from({ length: 8 }, () => split(source))]
  if (chars.length <= 64) {
    for (let i = 0; i <= chars.length; i++) variants.push([chars.slice(0, i).join(""), "", chars.slice(i).join("")])
  }
  for (const chunks of variants) {
    const batches = parse(chunks)
    assert.deepEqual(documentOf(batches), reference, JSON.stringify(chunks))
    inputs.push(JSON.stringify(chunks))
    expected.push(batches)
  }
}

const tmp = mkdtempSync(join(tmpdir(), "streamark-"))
try {
  const binary = join(tmp, "trace")
  execFileSync("swiftc", ["-O", "-module-cache-path", join(tmp, "cache"), "-o", binary,
    "examples/streamark/swift/Sources/StreamarkApp/Generated/Streamark.swift",
    "tests/streamark/main.swift"], { cwd: root, stdio: "inherit" })
  const result = execFileSync(binary, { input: inputs.join("\n") + "\n", encoding: "utf8", maxBuffer: 16 * 1024 * 1024 }).trimEnd().split("\n")
  assert.equal(result.length, expected.length)
  result.forEach((line, i) => assert.deepEqual(JSON.parse(line), expected[i], inputs[i]))
  console.log(cases.length, "documents,", inputs.length, "partitions: identical JS and Swift patch batches")
} finally {
  rmSync(tmp, { recursive: true, force: true })
}

if (process.argv.includes("--bench")) {
  function median(chunks) {
    const times = []
    for (let i = 0; i < 7; i++) {
      const parser = new StreamParser()
      const start = performance.now()
      for (const chunk of chunks) parser.feed(chunk)
      parser.finish()
      times.push(performance.now() - start)
    }
    return times.sort((a, b) => a - b)[3].toFixed(2)
  }

  const scalars = Array.from(sample)
  for (const size of [16, 32, 64, 128]) {
    const source = Array.from({ length: size * 1024 }, (_, i) => scalars[i % scalars.length]).join("")
    const chunks = Array.from(source.matchAll(/[^]{1,32}/gu), m => m[0])
    console.log(size * 1024, "scalars, median JS time in ms, 32-scalar chunks", median(chunks), "whole", median([source]))
  }
}
