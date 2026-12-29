import AppKit
import SwiftUI

// TextKit stores offsets in UTF-16. Keep the start of each run in the open
// block so a patch never has to know how the host indexes its text.
@MainActor
final class Renderer {
    let scroll = NSTextView.scrollableTextView()
    private let tourURL = URL(string: "https://github.com/unixzii/meta-lang/blob/main/docs/language-tour.md")!
    private let storage: NSTextStorage
    private var starts = [Int]()
    private var kind = BlockKind.paragraph

    init() {
        let view = scroll.documentView as! NSTextView
        view.isEditable = false
        view.textContainerInset = NSSize(width: 24, height: 24)
        storage = view.textStorage!
    }

    func reset() {
        starts.removeAll()
        storage.setAttributedString(NSAttributedString())
    }

    private func append(_ text: String, _ run: TextRun? = nil) {
        var size: CGFloat = 17
        var weight = NSFont.Weight.regular
        var mono = run?.code == true
        var color = NSColor.textColor
        switch kind {
        case .heading(let level):
            size = max(18, 48 - CGFloat(level) * 8)
            weight = .bold
        case .code:
            mono = true
        case .quote:
            color = .secondaryLabelColor
        default: break
        }
        if run?.bold == true { weight = .bold }
        var font = mono ? NSFont.monospacedSystemFont(ofSize: 14, weight: weight)
                        : NSFont.systemFont(ofSize: size, weight: weight)
        if run?.italic == true { font = NSFontManager.shared.convert(font, toHaveTrait: .italicFontMask) }
        var attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
        if mono { attributes[.backgroundColor] = NSColor.quaternaryLabelColor }
        if run?.strike == true { attributes[.strikethroughStyle] = 1 }
        var content = text
        switch run?.target {
        case .link(let address), .image(let address):
            if case .image = run?.target { content = "▧ " + (text.isEmpty ? "Image" : text) }
            if let url = URL(string: address, relativeTo: tourURL)?.absoluteURL,
               let scheme = url.scheme?.lowercased(),
               ["http", "https"].contains(scheme), url.host != nil {
                attributes[.link] = url
            }
        default: break
        }
        storage.append(NSAttributedString(string: content, attributes: attributes))
    }

    func apply(_ batch: [Patch]) {
        let follow = scroll.contentView.bounds.maxY >= (scroll.documentView?.bounds.height ?? 0) - 24
        storage.beginEditing()
        for patch in batch {
            switch patch {
            case .beginBlock(let block):
                kind = block
                switch block {
                case .quote: append("│  ")
                case .divider: append("────────────────────")
                case .listItem(let marker): append(marker.hasSuffix(".") ? marker + "  " : "•  ")
                default: break
                }
            case .appendText(let run):
                if case .code = kind { append(run.text) }
                else {
                    starts.append(storage.length)
                    append(run.text, run)
                }
            case .replaceTail(let count, let run):
                let start = starts[starts.count - Int(count)]
                storage.deleteCharacters(in: NSRange(location: start, length: storage.length - start))
                starts.removeLast(Int(count))
                starts.append(start)
                append(run.text, run)
            case .endBlock:
                starts.removeAll(keepingCapacity: true)
                if case .listItem = kind { append("\n") }
                else { append("\n\n") }
            }
        }
        storage.endEditing()
        if follow { (scroll.documentView as? NSTextView)?.scrollToEndOfDocument(nil) }
    }
}

private struct Output: NSViewRepresentable {
    let renderer: Renderer
    func makeNSView(context: Context) -> NSScrollView { renderer.scroll }
    func updateNSView(_ view: NSScrollView, context: Context) {}
}

private struct Demo: View {
    @State private var source = (try? String(contentsOf: URL(filePath: #filePath)
        .deletingLastPathComponent().appending(path: "../../../web/language-tour.md"), encoding: .utf8)) ?? "# Streamark\n\nPaste **Markdown** here."
    @State private var renderer = Renderer()
    @State private var paused = false
    @State private var complete = false
    @State private var speed = 1
    @State private var revision = 0
    @State private var patches = 0

    var body: some View {
        HSplitView {
            TextEditor(text: $source)
                .font(.system(size: 14, design: .monospaced))
                .scrollContentBackground(.hidden)
                .padding(20)
                .background(.black)
                .environment(\.colorScheme, .dark)
                .frame(minWidth: 320)
            Output(renderer: renderer).frame(minWidth: 360)
        }
        .frame(minHeight: 420)
        .toolbar {
            Text("\(patches) patches").monospacedDigit()
            Button("\(speed)×") { speed = speed == 8 ? 1 : speed * 2 }
            Button(paused ? "Resume" : "Pause") { paused.toggle() }.disabled(complete)
            Button("Replay") { revision += 1 }
        }
        .task(id: revision) {
            paused = false
            complete = false
            patches = 0
            renderer.reset()
            let parser = StreamParser()
            var remaining = source.unicodeScalars[...]
            while !remaining.isEmpty {
                do { try await Task.sleep(for: .milliseconds(80)) }
                catch { return }
                if paused { continue }
                let chunk = remaining.prefix(4 * speed)
                remaining = remaining[chunk.endIndex...]
                let batch = parser.feed(String(chunk))
                patches += batch.count
                renderer.apply(batch)
            }
            let batch = parser.finish()
            patches += batch.count
            renderer.apply(batch)
            complete = true
        }
    }
}

@main
struct StreamarkApp: App {
    var body: some Scene {
        WindowGroup("Streamark") { Demo() }.defaultSize(width: 1120, height: 740)
    }
}
