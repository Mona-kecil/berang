import Foundation
import CoreSpeech

extension PocketSpeech: Speech {}

enum PocketVoice {
    static var downloadSize: Int64 { PocketSpeech.downloadSize }
    static var isInstalled: Bool { PocketSpeech.isInstalled() }
    static var names: [String] { PocketSpeech.voices() }

    static func install(progress: @escaping @MainActor (Double) -> Void) async throws {
        try await PocketSpeech.install(progress: progress)
    }

    static func load() async throws -> any Speech {
        let runtime = Bundle.main.bundleURL.appending(path: "Contents/Frameworks/libonnxruntime.dylib")
        return try await PocketSpeech.load(runtime: runtime)
    }
}
