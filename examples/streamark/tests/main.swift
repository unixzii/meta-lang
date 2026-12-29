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

func trace(_ patches: [Patch]) -> [[String]] {
    patches.map { patch in
        switch patch {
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
    let batches = chunks.map { parser.feed($0) } + [parser.finish()]
    precondition(parser.finish().isEmpty && parser.feed("ignored").isEmpty)
    let data = try JSONEncoder().encode(batches.map(trace))
    print(String(decoding: data, as: UTF8.self))
}
