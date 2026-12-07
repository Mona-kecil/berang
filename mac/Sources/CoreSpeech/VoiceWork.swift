import BerangCore
import Foundation
import Synchronization

struct VoiceWork: Sendable {
    private let queue: DispatchQueue

    init(label: String) {
        queue = DispatchQueue(label: label, qos: .userInitiated)
    }

    static func install(
        progress: @MainActor (Double) -> Void,
        start: @escaping @Sendable (VoiceProgress) throws -> Void
    ) async throws {
        let (updates, continuation) = AsyncStream.makeStream(of: Double.self, bufferingPolicy: .bufferingNewest(1))
        let download = Task.detached(priority: .userInitiated) {
            defer { continuation.finish() }
            try start(VoiceProgress(updates: continuation))
        }
        try await withTaskCancellationHandler {
            for await update in updates { await progress(update) }
            try await download.value
        } onCancel: {
            download.cancel()
        }
    }

    func run(_ work: @escaping @Sendable () throws -> Void) async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
            queue.async { done.resume(with: Result(catching: work)) }
        }
    }

    func stream(
        _ work: @escaping @Sendable (VoiceSamples) throws -> Void
    ) -> AsyncThrowingStream<[Float], Error> {
        AsyncThrowingStream { continuation in
            let sink = VoiceSamples(continuation: continuation)
            continuation.onTermination = { [weak sink] _ in sink?.cancelled.withLock { $0 = true } }
            queue.async {
                guard !sink.cancelled.withLock({ $0 }) else { return }
                do {
                    try work(sink)
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
        }
    }
}

final class VoiceProgress: PocketProgress, KittenProgress, PhononProgress {
    let updates: AsyncStream<Double>.Continuation

    init(updates: AsyncStream<Double>.Continuation) { self.updates = updates }

    func update(fraction: Double) -> Bool {
        guard !Task.isCancelled else { return false }
        if case .terminated = updates.yield(fraction) { return false }
        return true
    }
}

final class VoiceSamples: PocketSamples, KittenSamples, PhononSamples {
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

struct VoiceFailure: Error, CustomStringConvertible {
    let description: String
}
