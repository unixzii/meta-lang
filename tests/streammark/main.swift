import Foundation

func kindName(_ kind: BlockKind) -> String {
    switch kind {
    case .paragraph: "p"
    case .divider: "hr"
    case .heading(let level): "h\(level)"
    case .code(let info): "code:" + info
    case .quote: "quote"
    case .listItem(let marker): "item:" + marker
    }
}

func runInfo(_ run: TextRun) -> [String] {
    var style = ""
    if run.bold { style += "B" }
    if run.italic { style += "I" }
    if run.strike { style += "S" }
    if run.code { style += "C" }
    switch run.target {
    case .none: break
    case .link(let url): style += "@" + url
    case .image(let url): style += "!" + url
    }
    return [style, run.text]
}

func trace(_ patches: List<Patch>) -> [[String]] {
    (0..<patches.size).map { index in
        switch patches.get(index) {
        case .beginBlock(let kind): ["begin", kindName(kind)]
        case .appendText(let run): ["add"] + runInfo(run)
        case .replaceTail(let count, let run): ["replace", String(count)] + runInfo(run)
        case .endBlock: ["end"]
        }
    }
}

while let line = readLine() {
    let chunks = try JSONDecoder().decode([String].self, from: Data(line.utf8))
    let parser = StreamParser()
    let batches = chunks.map { trace(parser.feed($0)) } + [trace(parser.finish())]
    precondition(parser.finish().isEmpty && parser.feed("ignored").isEmpty)
    let data = try JSONEncoder().encode(batches)
    print(String(decoding: data, as: UTF8.self))
}
