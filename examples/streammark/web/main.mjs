import { StreamParser } from "./gen/Streammark.mjs"

const $ = selector => document.querySelector(selector)
const article = $("article")
const stream = $("#stream")
const log = $("#log")
const editor = $("#editor")

function renderRun(run) {
  const target = run.target
  const link = target.tag !== "none" && /^https?:\/\//i.test(target.value)
  const node = document.createElement(link ? "a" : "span")
  if (link) {
    node.href = target.value
    node.target = "_blank"
    node.rel = "noopener noreferrer"
  }
  // Never automatically request a model-supplied image URL.
  node.textContent = target.tag === "image" ? "▧ " + (run.text || "Image") : run.text
  for (const style of ["bold", "italic", "strike", "code"]) {
    if (run[style]) node.classList.add(style)
  }
  return node
}

function begin(kind) {
  const tag = { paragraph: "p", heading: "h" + kind.value, code: "pre", quote: "blockquote", listItem: "div", divider: "hr" }
  const block = document.createElement(tag[kind.tag])
  article.append(block)
  if (kind.tag === "listItem") {
    block.className = "item"
    block.dataset.marker = kind.value.endsWith(".") ? kind.value : "•"
    const body = document.createElement("div")
    block.append(body)
    return body
  }
  if (kind.tag === "code") block.dataset.lang = kind.value
  return block
}

let parser, active, chars, index, timer
let chunks, patches, blocks
let speed = 1

function apply(patch) {
  switch (patch.tag) {
    case "beginBlock":
      active = begin(patch.value)
      blocks++
      return patch.value.tag + " " + (patch.value.value ?? "")
    case "appendText":
      if (active.tagName === "PRE") {
        if (!active.firstChild) active.append(document.createTextNode(""))
        active.firstChild.appendData(patch.value.text)
      } else active.append(renderRun(patch.value))
      return JSON.stringify(patch.value.text)
    case "replaceTail":
      for (let i = 0; i < patch.count; i++) active.lastChild.remove()
      active.append(renderRun(patch.run))
      return "−" + patch.count + " " + patch.run.target.tag + " " + JSON.stringify(patch.run.text)
    case "endBlock":
      active = null
      return ""
  }
}

function render(batch) {
  const follow = article.scrollHeight - article.scrollTop - article.clientHeight < 24
  for (let i = 0; i < batch.size; i++) {
    const patch = batch.get(i)
    const line = document.createElement("div")
    const number = document.createElement("span")
    const op = document.createElement("strong")
    number.textContent = String(++patches).padStart(3, "0")
    op.textContent = patch.tag
    line.append(number, op, apply(patch))
    log.append(line)
    if (log.childElementCount > 300) log.firstChild.remove()
  }
  if (follow) article.scrollTop = article.scrollHeight
  log.scrollTop = log.scrollHeight
  $("#chunks").textContent = chunks + " chunks"
  $("#count").textContent = patches + " patches"
  $("#blocks").textContent = blocks + " blocks"
}

function playback(play) {
  clearInterval(timer)
  timer = null
  const done = index === chars.length
  const editing = !editor.hidden
  $("#pause").disabled = done || editing
  $("#pause").textContent = play || done ? "Pause" : "Resume"
  $("#status").textContent = editing ? "Editing" : done ? "Complete" : play ? "● Live" : "Paused"
  stream.classList.toggle("live", play)
  if (play) timer = setInterval(step, 80 / speed)
}

function step() {
  const chunk = chars.slice(index, index + 4).join("")
  index += Array.from(chunk).length
  chunks++
  stream.firstChild.appendData(chunk)
  stream.scrollTop = stream.scrollHeight
  render(parser.feed(chunk))
  if (index === chars.length) {
    render(parser.finish())
    playback(false)
  }
}

function showLog(visible) {
  stream.hidden = visible
  log.hidden = !visible
  $("#source").setAttribute("aria-pressed", String(!visible))
  $("#patches").setAttribute("aria-pressed", String(visible))
  const pane = visible ? log : stream
  pane.scrollTop = pane.scrollHeight
}

function replay() {
  editor.hidden = true
  $("#edit").textContent = "Edit"
  $("#source").disabled = $("#patches").disabled = false
  showLog($("#patches").getAttribute("aria-pressed") === "true")
  parser = new StreamParser()
  chars = Array.from(editor.value)
  index = chunks = patches = blocks = 0
  article.replaceChildren()
  log.replaceChildren()
  stream.replaceChildren(document.createTextNode(""))
  render(parser.feed(""))
  playback(chars.length > 0)
}

$("#edit").onclick = () => {
  if (!editor.hidden) return replay()
  $("#source").disabled = $("#patches").disabled = true
  $("#edit").textContent = "Run ↵"
  stream.hidden = log.hidden = true
  editor.hidden = false
  playback(false)
  editor.focus()
}
editor.onkeydown = event => {
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
    event.preventDefault()
    replay()
  }
}
$("#source").onclick = () => showLog(false)
$("#patches").onclick = () => showLog(true)
$("#pause").onclick = () => playback(!timer)
$("#replay").onclick = replay
$("#speed").onclick = () => {
  speed = speed === 4 ? 1 : speed * 2
  $("#speed").textContent = speed + "×"
  if (timer) playback(true)
}

editor.value = await (await fetch("./sample.md")).text()
replay()
