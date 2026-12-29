const tourURL = "https://github.com/unixzii/meta-lang/blob/main/docs/language-tour.md"
const styles = ["bold", "italic", "strike", "code"]

function renderRun(run) {
  const target = run.target
  const url = target.tag !== "none" && URL.canParse(target.value, tourURL)
    ? new URL(target.value, tourURL) : null
  const link = url && (url.protocol === "https:" || url.protocol === "http:")
  const node = document.createElement(link ? "a" : "span")
  if (link) {
    node.href = url.href
    node.target = "_blank"
    node.rel = "noopener noreferrer"
  }
  // Never automatically request a model-supplied image URL.
  node.textContent = target.tag === "image" ? "▧ " + (run.text || "Image") : run.text
  for (const style of styles) {
    if (run[style]) node.classList.add(style)
  }
  return node
}

export function mountStreamark(view, controls, StreamParser, source) {
  view.innerHTML = `
    <section class="input">
      <div class="bar">
        <b>01</b>
        <button id="source" aria-pressed="true">Source</button>
        <button id="patches" aria-pressed="false">Patches</button>
        <button id="edit">Edit</button>
      </div>
      <pre id="stream"></pre>
      <pre id="log" hidden></pre>
      <textarea id="editor" aria-label="Markdown source" spellcheck="false" hidden></textarea>
      <footer><span id="chunks"></span><span id="count"></span></footer>
    </section>
    <section>
      <div class="bar"><b>02</b> Rendered output <span id="status"></span></div>
      <article></article>
      <footer><span id="blocks"></span><span>Streamark.meta → JS</span></footer>
    </section>
    `
  const $ = selector => view.querySelector(selector) || controls.querySelector(selector)
  const article = $("article")
  const stream = $("#stream")
  const log = $("#log")
  const editor = $("#editor")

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
  let playing = false
  let visible = true

  // Patches count logical runs. Keep their DOM offsets only for the open
  // block so a link preview can share a span with the text before it.
  const runs = []

  function appendRun(run) {
    const last = runs.at(-1)
    if (last && last.run.target.tag === "none" && run.target.tag === "none" &&
        styles.every(style => last.run[style] === run[style])) {
      const text = last.node.firstChild
      runs.push({ node: last.node, offset: text.length, run })
      text.appendData(run.text)
    } else {
      const node = renderRun(run)
      runs.push({ node, offset: 0, run })
      active.append(node)
    }
  }

  function replaceTail(count, run) {
    const { node, offset } = runs[runs.length - count]
    runs.length -= count
    while (active.lastChild !== node) active.lastChild.remove()
    if (offset === 0) node.remove()
    else node.firstChild.deleteData(offset, node.firstChild.length - offset)
    appendRun(run)
  }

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
        } else appendRun(patch.value)
        return JSON.stringify(patch.value.text)
      case "replaceTail":
        replaceTail(patch.count, patch.run)
        return "−" + patch.count + " " + patch.run.target.tag + " " + JSON.stringify(patch.run.text)
      case "endBlock":
        runs.length = 0
        active = null
        return ""
    }
  }

  function render(batch) {
    for (const patch of batch) {
      const line = document.createElement("div")
      const number = document.createElement("span")
      const op = document.createElement("strong")
      number.textContent = String(++patches).padStart(3, "0")
      op.textContent = patch.tag
      line.append(number, op, apply(patch))
      log.append(line)
      if (log.childElementCount > 300) log.firstChild.remove()
    }
    $("#chunks").textContent = chunks + (chunks === 1 ? " chunk" : " chunks")
    $("#count").textContent = patches + (patches === 1 ? " patch" : " patches")
    $("#blocks").textContent = blocks + (blocks === 1 ? " block" : " blocks")
  }

  // A single growing preformatted text node forces a reflow of the entire
  // source. Seal blocks at line boundaries so wrapping and tabs stay intact.
  function appendSource(chunk) {
    const tail = stream.lastElementChild
    const split = tail.firstChild.length >= 512 ? chunk.indexOf("\n") : -1
    if (split === -1) {
      tail.firstChild.appendData(chunk)
      return
    }
    tail.firstChild.appendData(chunk.slice(0, split + 1))
    stream.append(sourceBlock(chunk.slice(split + 1)))
  }

  function sourceBlock(text) {
    const block = document.createElement("span")
    block.append(document.createTextNode(text))
    return block
  }

  function playback(play) {
    playing = play
    clearInterval(timer)
    timer = null
    const done = index === chars.length
    const editing = !editor.hidden
    $("#pause").disabled = done || editing
    $("#pause").classList.toggle("is-paused", !play && !done)
    $("#pause span").textContent = play || done ? "Pause" : "Resume"
    $("#status").textContent = editing ? "Editing" : done ? "Complete" : play ? "● Live" : "Paused"
    stream.classList.toggle("live", play)
    if (play && visible) {
      article.scrollTop = article.scrollHeight
      timer = setInterval(step, 40)
    }
  }

  function step(size = 16 * speed) {
    const follow = article.scrollHeight - article.scrollTop - article.clientHeight < 24
    const chunk = chars.slice(index, index + size).join("")
    index = Math.min(index + size, chars.length)
    chunks++
    appendSource(chunk)
    render(parser.feed(chunk))
    if (index === chars.length) {
      render(parser.finish())
      playback(false)
    }
    const pane = stream.hidden ? log : stream
    pane.scrollTop = pane.scrollHeight
    if (follow) article.scrollTop = article.scrollHeight
  }

  function showLog(visible) {
    stream.hidden = visible
    log.hidden = !visible
    $("#source").setAttribute("aria-pressed", String(!visible))
    $("#patches").setAttribute("aria-pressed", String(visible))
    const pane = visible ? log : stream
    pane.scrollTop = pane.scrollHeight
  }

  function replay(preview = false) {
    editor.hidden = true
    $("#edit").textContent = "Edit"
    $("#source").disabled = $("#patches").disabled = false
    showLog($("#patches").getAttribute("aria-pressed") === "true")
    parser = new StreamParser()
    runs.length = 0
    chars = Array.from(editor.value)
    index = chunks = patches = blocks = 0
    article.replaceChildren()
    log.replaceChildren()
    stream.replaceChildren(sourceBlock(""))
    if (preview && chars.length) step(view.clientWidth <= 760 ? 60 : 240)
    else render(parser.feed(""))
    playback(index < chars.length && !(preview && matchMedia("(prefers-reduced-motion: reduce)").matches))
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
  $("#pause").onclick = () => playback(!playing)
  $("#replay").onclick = () => replay()
  $("#speed").onclick = () => {
    speed = speed === 8 ? 1 : speed * 2
    $("#speed").textContent = speed + "×"
  }

  editor.value = source
  replay(true)
  return {
    setVisible(value) {
      if (visible === value) return
      visible = value
      playback(playing)
    }
  }
}
