// Minimal SwiftUI Canvas host (~85 lines). Zero UI chrome; 100% logic lives in Meta.

import AppKit
import SwiftUI

private final class SwiftUIPixelCanvas: PixelCanvas {
    private let context: GraphicsContext
    private let size: CGSize
    private let ink = GraphicsContext.Shading.color(Color(white: 0.04))

    init(context: GraphicsContext, size: CGSize) {
        self.context = context
        self.size = size
    }

    func clear() {
        context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
    }

    func fillRect(_ x: Double, _ y: Double, _ width: Double, _ height: Double) {
        context.fill(Path(CGRect(x: x, y: y, width: width, height: height)), with: ink)
    }
}

@MainActor
private final class HostState: ObservableObject {
    let scene = SolidScene()
    private var lastTick: Date?
    private var dragging = false

    func frame(now: Date, context: GraphicsContext, size: CGSize) {
        let dt = lastTick.map { now.timeIntervalSince($0) } ?? (1.0 / 60.0)
        lastTick = now
        scene.step(dt)
        scene.render(SwiftUIPixelCanvas(context: context, size: size), size.width, size.height)
    }

    func dragChanged(_ point: CGPoint) {
        if !dragging {
            dragging = true
            scene.onPointerDown(point.x, point.y)
        } else {
            scene.onPointerMove(point.x, point.y)
        }
    }

    func dragEnded(_ point: CGPoint) {
        dragging = false
        scene.onPointerUp(point.x, point.y)
    }
}

private struct StageView: View {
    @StateObject private var host = HostState()

    var body: some View {
        TimelineView(.animation) { timeline in
            Canvas { context, size in
                host.frame(now: timeline.date, context: context, size: size)
            }
            .onContinuousHover { phase in
                switch phase {
                case .active(let location): host.scene.onPointerMove(location.x, location.y)
                case .ended: host.scene.onPointerLeave()
                }
            }
            .gesture(
                DragGesture(minimumDistance: 0, coordinateSpace: .local)
                    .onChanged { host.dragChanged($0.location) }
                    .onEnded { host.dragEnded($0.location) }
            )
        }
        .background(.white)
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApplication.shared.setActivationPolicy(.regular)
        NSApplication.shared.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main
struct SolidSwiftUIApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var delegate

    var body: some Scene {
        WindowGroup("Meta — 1-Bit SIMD Solid") {
            StageView().frame(minWidth: 680, minHeight: 680)
        }
    }
}
