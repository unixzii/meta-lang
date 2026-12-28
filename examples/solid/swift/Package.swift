// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "SolidApp",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(
            name: "SolidApp",
            path: "Sources/SolidApp"
        )
    ]
)
