import BerangCore
import Foundation
import Synchronization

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
        let (updates, continuation) = AsyncStream.makeStream(of: Double.self, bufferingPolicy: .bufferingNewest(1))
        let download = Task.detached(priority: .userInitiated) {
            defer { continuation.finish() }
            try readableError {
                try installKitten(root: folder.path, progress: Progress(updates: continuation))
            }
        }
        try await withTaskCancellationHandler {
            for await update in updates { await progress(update) }
            try await download.value
        } onCancel: {
            download.cancel()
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
    private let queue = DispatchQueue(label: "berang.kitten", qos: .userInitiated)

    private init(model: KittenModel) { self.model = model }

    public func setVoice(_ name: String) async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
            queue.async { done.resume(with: Result { try readableError { try self.model.setVoice(name: name) } }) }
        }
    }

    public func stream(_ text: String) -> AsyncThrowingStream<[Float], Error> {
        AsyncThrowingStream { continuation in
            let sink = Samples(continuation: continuation)
            continuation.onTermination = { [weak sink] _ in sink?.cancelled.withLock { $0 = true } }
            queue.async {
                guard !sink.cancelled.withLock({ $0 }) else { return }
                do {
                    try readableError { try self.model.speak(text: text, sink: sink) }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
        }
    }
}

private final class Progress: KittenProgress {
    let updates: AsyncStream<Double>.Continuation

    init(updates: AsyncStream<Double>.Continuation) { self.updates = updates }

    func update(fraction: Double) -> Bool {
        guard !Task.isCancelled else { return false }
        if case .terminated = updates.yield(fraction) { return false }
        return true
    }
}

private final class Samples: KittenSamples {
    let cancelled = Mutex(false)
    let continuation: AsyncThrowingStream<[Float], Error>.Continuation

    init(continuation: AsyncThrowingStream<[Float], Error>.Continuation) {
        self.continuation = continuation
    }

    func push(samples: [Float]) -> Bool {
        if case .terminated = continuation.yield(samples) { return false }
        return true
    }
}

private struct VoiceFailure: Error, CustomStringConvertible {
    let description: String
}

private func readableError<T>(_ run: () throws -> T) throws -> T {
    do { return try run() }
    catch KittenError.Failed(let message) { throw VoiceFailure(description: message) }
}
