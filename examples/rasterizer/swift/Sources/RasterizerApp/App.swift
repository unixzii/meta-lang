import AppKit
import SwiftUI

private final class CanvasSurface: Surface {
    let context: GraphicsContext
    let scale: Double

    init(_ context: GraphicsContext, _ scale: Double) {
        self.context = context
        self.scale = scale
    }

    private func snap(_ x: Double) -> Double { (x * scale).rounded() / scale }

    func rect(_ x: Double, _ y: Double, _ w: Double, _ h: Double, _ gray: Double) {
        let frame = CGRect(x: snap(x), y: snap(y), width: snap(x + w) - snap(x), height: snap(y + h) - snap(y))
        context.fill(Path(frame), with: .color(Color(white: gray)))
    }

    func line(_ x: Double, _ y: Double, _ x2: Double, _ y2: Double, _ width: Double, _ gray: Double) {
        var path = Path()
        path.move(to: CGPoint(x: x, y: y))
        path.addLine(to: CGPoint(x: x2, y: y2))
        context.stroke(path, with: .color(Color(white: gray)), style: StrokeStyle(lineWidth: width, lineCap: .round))
    }

    func circle(_ x: Double, _ y: Double, _ radius: Double, _ gray: Double) {
        let frame = CGRect(x: x - radius, y: y - radius, width: radius * 2, height: radius * 2)
        context.fill(Path(ellipseIn: frame), with: .color(Color(white: gray)))
    }

    func text(_ value: String, _ x: Double, _ y: Double, _ size: Double, _ mono: Bool, _ anchor: Double, _ gray: Double) {
        let text = Text(verbatim: value)
            .font(.system(size: size, weight: mono ? .medium : .bold, design: mono ? .monospaced : .default))
            .tracking(size * (mono ? 0.07 : -0.045))
            .foregroundColor(Color(white: gray))
        context.draw(text, at: CGPoint(x: x, y: y), anchor: UnitPoint(x: anchor, y: 0.5))
    }
}

@MainActor
private final class Host: ObservableObject {
    let scene = Rasterizer()
    var lastFrame: Date?
    var dragging = false

    init() {
        if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion { scene.togglePause() }
    }

    func frame(_ now: Date, _ surface: CanvasSurface, _ size: CGSize) {
        scene.step(now.timeIntervalSince(lastFrame ?? now))
        lastFrame = now
        scene.render(surface, size.width, size.height)
    }
}

private struct Stage: View {
    @StateObject private var host = Host()
    @Environment(\.displayScale) private var scale

    var body: some View {
        TimelineView(.animation) { timeline in
            Canvas { context, size in
                host.frame(timeline.date, CanvasSurface(context, scale), size)
            }
            .onContinuousHover { phase in
                switch phase {
                case .active(let p): host.scene.onPointerMove(p.x, p.y)
                case .ended: host.scene.onPointerLeave()
                }
            }
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { event in
                    if !host.dragging {
                        host.scene.onPointerDown(event.startLocation.x, event.startLocation.y)
                        host.dragging = true
                    }
                    host.scene.onPointerMove(event.location.x, event.location.y)
                }
                .onEnded { event in
                    host.scene.onPointerUp(event.location.x, event.location.y)
                    host.dragging = false
                })
            .simultaneousGesture(SpatialTapGesture(count: 2).onEnded { event in
                host.scene.onDoubleClick(event.location.x, event.location.y)
            })
        }
    }
}

@main
struct RasterizerApp: App {
    var body: some Scene {
        WindowGroup("Meta — Rasterizer") {
            Stage()
                .frame(minWidth: 800, minHeight: 480)
                .onAppear {
                    NSApp.setActivationPolicy(.regular)
                    NSApp.activate(ignoringOtherApps: true)
                }
        }
        .defaultSize(width: 1200, height: 760)
    }
}
