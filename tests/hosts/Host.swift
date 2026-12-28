open class NativeView {
    public private(set) var events: [Int32]

    public init(context: Int32) {
        events = [context]
    }

    public func dispatch(_ width: Int32) {
        layout(width)
    }

    open func layout(_ width: Int32) {
        events.append(width)
    }

    public func resize(to width: Int32) {
        events.append(width)
    }
}

public final class NativeButton {
    private var onClick: (() -> Void)?

    public init() {}

    public func setOnClick(_ handler: @escaping () -> Void) {
        onClick = handler
    }

    public func click() {
        onClick?()
    }
}
