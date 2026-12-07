// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Berang",
    platforms: [.macOS(.v15)],
    dependencies: [
        .package(url: "https://github.com/gradium-ai/xn-ptts.git", exact: "0.7.1"),
        .package(url: "https://github.com/sparkle-project/Sparkle.git", exact: "2.10.1"),
    ],
    targets: [
        // The Rust core. core/build-apple.sh makes both from core/ffi, so run it before building.
        .binaryTarget(name: "BerangCoreFFI", path: "Generated/BerangCoreFFI.xcframework"),
        .target(name: "BerangCore", dependencies: ["BerangCoreFFI"], path: "Generated/BerangCore",
                linkerSettings: [.linkedFramework("Security"), .linkedFramework("SystemConfiguration")]),
        .target(name: "TextGrab", dependencies: ["BerangCore"]),
        .target(name: "Timeline", dependencies: ["BerangCore"]),
        .target(name: "CoreSpeech", dependencies: ["BerangCore"]),
        .executableTarget(name: "berang-grab", dependencies: ["TextGrab", "BerangCore"]),
        .executableTarget(name: "page-viewer"),
        .executableTarget(name: "berang-say", dependencies: [
            "BerangCore", "CoreSpeech", .product(name: "ptts", package: "xn-ptts"),
        ]),
        .executableTarget(name: "Berang", dependencies: [
            "BerangCore", "TextGrab", "Timeline", "CoreSpeech", .product(name: "ptts", package: "xn-ptts"),
            .product(name: "Sparkle", package: "Sparkle"),
        ]),
        .testTarget(name: "BerangCoreTests", dependencies: ["BerangCore"]),
        .testTarget(name: "TextGrabTests", dependencies: ["TextGrab", "BerangCore"], exclude: ["Pages"]),
        .testTarget(name: "TimelineTests", dependencies: ["Timeline", "BerangCore"]),
    ]
)
