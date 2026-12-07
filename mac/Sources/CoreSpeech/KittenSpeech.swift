import BerangCore
import Foundation

public final class KittenSpeech: Sendable {
    public static let directory = URL.applicationSupportDirectory.appending(path: "Berang/Kitten", directoryHint: .isDirectory)

    public static var downloadSize: Int64 { Int64(kittenDownloadSize()) }

    public static func isInstalled(at folder: URL = directory) -> Bool {
        kittenInstalled(root: folder.path)
    }

    public static func voices(at folder: URL = directory) -> [String] {
        kittenVoices(root: folder.path)
    }

    public static func install(at folder: URL = directory, progress: @MainActor (Double) -> Void) async throws {
        try await VoiceWork.install(progress: progress) { updates in
            try readableError { try installKitten(root: folder.path, progress: updates) }
        }
    }

    public static func load(from folder: URL = directory, runtime: URL? = nil) async throws -> KittenSpeech {
        try await Task.detached(priority: .userInitiated) {
            try readableError {
                KittenSpeech(model: try KittenModel.load(root: folder.path, runtime: runtime?.path))
            }
        }.value
    }

    public static func phonemizer(in folder: URL = directory, cache: URL? = nil) throws -> KittenPhonemizer {
        try readableError {
            try KittenPhonemizer.load(root: folder.path, cache: cache?.path)
        }
    }

    private let model: KittenModel
    private let work = VoiceWork(label: "berang.kitten")

    private init(model: KittenModel) { self.model = model }

    public func setVoice(_ name: String) async throws {
        try await work.run { try readableError { try self.model.setVoice(name: name) } }
    }

    public func stream(_ text: String) -> AsyncThrowingStream<[Float], Error> {
        work.stream { samples in
            try readableError { try self.model.speak(text: text, sink: samples) }
        }
    }
}

private func readableError<T>(_ run: () throws -> T) throws -> T {
    do { return try run() }
    catch KittenError.Failed(let message) { throw VoiceFailure(description: message) }
}
