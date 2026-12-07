import BerangCore
import Foundation

public final class PocketSpeech: Sendable {
    public static let directory = URL.applicationSupportDirectory.appending(path: "Berang/Pocket", directoryHint: .isDirectory)

    public static var downloadSize: Int64 { Int64(pocketDownloadSize()) }

    public static func isInstalled(at folder: URL = directory) -> Bool {
        pocketInstalled(root: folder.path)
    }

    public static func voices(at folder: URL = directory) -> [String] {
        pocketVoices(root: folder.path)
    }

    public static func install(at folder: URL = directory, progress: @MainActor (Double) -> Void) async throws {
        try await VoiceWork.install(progress: progress) { updates in
            try readableError { try installPocket(root: folder.path, progress: updates) }
        }
    }

    public static func load(from folder: URL = directory, runtime: URL? = nil) async throws -> PocketSpeech {
        try await Task.detached(priority: .userInitiated) {
            try readableError {
                PocketSpeech(model: try PocketModel.load(root: folder.path, runtime: runtime?.path))
            }
        }.value
    }

    private let model: PocketModel
    private let work = VoiceWork(label: "berang.pocket")

    private init(model: PocketModel) { self.model = model }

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
    catch PocketError.Failed(let message) { throw VoiceFailure(description: message) }
}
