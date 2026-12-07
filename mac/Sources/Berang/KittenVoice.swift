import Foundation
import KittenSpeech

extension KittenSpeech: Speech {}

enum KittenVoice {
    static var downloadSize: Int64 { KittenSpeech.downloadSize }
    static var isInstalled: Bool { KittenSpeech.isInstalled() }
    static var names: [String] { KittenSpeech.voices() }

    static func install(progress: @escaping @MainActor (Double) -> Void) async throws {
        try await KittenSpeech.install(progress: progress)
    }

    static func load() async throws -> any Speech {
        let runtime = Bundle.main.bundleURL.appending(path: "Contents/Frameworks/libonnxruntime.dylib")
        return try await KittenSpeech.load(runtime: runtime)
    }
}
