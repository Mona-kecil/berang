import BerangCore
import Foundation

public final class PhononVoice: Sendable {
    private static let directory = URL.applicationSupportDirectory.appending(path: "PhononTTS", directoryHint: .isDirectory)

    public static var downloadSize: Int64 { Int64(phononDownloadSize()) }
    public static var names: [String] { phononVoices(root: directory.path) }

    public static func install(progress: @escaping @MainActor (Double) -> Void) async throws {
        try await VoiceWork.install(progress: progress) { updates in
            try readableError { try installPhonon(root: directory.path, progress: updates) }
        }
        var folder = directory.appending(path: "cpu-31m-en", directoryHint: .isDirectory)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
    }

    public static func load() async throws -> PhononVoice {
        try await Task.detached(priority: .userInitiated) {
            try readableError { PhononVoice(model: try PhononModel.load(root: directory.path)) }
        }.value
    }

    private let model: PhononModel
    private let work = VoiceWork(label: "berang.phonon")

    private init(model: PhononModel) { self.model = model }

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
    catch PhononError.Failed(let message) { throw VoiceFailure(description: message) }
}
