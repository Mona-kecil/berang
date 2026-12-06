// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Berang",
    platforms: [.macOS(.v15)],
    dependencies: [
        .package(url: "https://github.com/gradium-ai/xn-ptts.git", exact: "0.7.1"),
        .package(url: "https://github.com/Blaizzy/mlx-audio-swift.git", exact: "0.2.1"),
        .package(url: "https://github.com/ml-explore/mlx-swift.git", exact: "0.33.0"),
        .package(url: "https://github.com/huggingface/swift-huggingface.git", exact: "1.0.1"),
        .package(url: "https://github.com/sparkle-project/Sparkle.git", exact: "2.10.1"),
    ],
    targets: [
        // The Rust core. core/build-apple.sh makes both from core/ffi, so run it before building.
        .binaryTarget(name: "BerangCoreFFI", path: "Generated/BerangCoreFFI.xcframework"),
        .target(name: "BerangCore", dependencies: ["BerangCoreFFI"], path: "Generated/BerangCore"),
        .target(name: "TextGrab", dependencies: ["BerangCore"]),
        .target(name: "Timeline", dependencies: ["BerangCore"]),
        .target(name: "Keys"),
        .target(name: "Heteronyms"),
        .target(name: "Kitten", dependencies: [
            "Heteronyms",
            .product(name: "MLX", package: "mlx-swift"), .product(name: "MLXNN", package: "mlx-swift"),
            .product(name: "MLXFast", package: "mlx-swift"), .product(name: "MLXAudioCore", package: "mlx-audio-swift"),
            .product(name: "MLXAudioTTS", package: "mlx-audio-swift"), .product(name: "HuggingFace", package: "swift-huggingface"),
        ]),
        .executableTarget(name: "berang-grab", dependencies: ["TextGrab", "BerangCore"]),
        .executableTarget(name: "page-viewer"),
        .executableTarget(name: "berang-say", dependencies: [
            "BerangCore", "Kitten", .product(name: "ptts", package: "xn-ptts"),
            .product(name: "MLXAudioTTS", package: "mlx-audio-swift"), .product(name: "HuggingFace", package: "swift-huggingface"),
        ]),
        .executableTarget(name: "Berang", dependencies: [
            "BerangCore", "TextGrab", "Timeline", "Kitten", "Keys", .product(name: "ptts", package: "xn-ptts"),
            .product(name: "MLXAudioTTS", package: "mlx-audio-swift"), .product(name: "HuggingFace", package: "swift-huggingface"),
            .product(name: "Sparkle", package: "Sparkle"),
        ]),
        .testTarget(name: "BerangCoreTests", dependencies: ["BerangCore"]),
        .testTarget(name: "TextGrabTests", dependencies: ["TextGrab", "BerangCore"], exclude: ["Pages"]),
        .testTarget(name: "TimelineTests", dependencies: ["Timeline", "BerangCore"]),
        .testTarget(name: "KeysTests", dependencies: ["Keys"]),
        .testTarget(name: "HeteronymsTests", dependencies: ["Heteronyms"]),
    ]
)
