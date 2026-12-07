import AppKit
import BerangCore
import CoreSpeech
import Observation
import UniformTypeIdentifiers

/// The Mac player's view of the Rust session (model/Player.tla).
@MainActor @Observable final class Player {
    enum State: Equatable {
        case idle, downloading, loading, recognizing, playing, paused
        case failed(Failure)

        var isFailed: Bool { if case .failed = self { true } else { false } }
    }

    struct Failure: Equatable {
        let message: String
        let permission: Permission?

        init(_ failure: SessionFailure) {
            message = failure.message
            permission = switch failure.permission {
            case .accessibility: .accessibility
            case .screenRecording: .screenRecording
            case nil: nil
            }
        }
    }

    typealias StagedFile = SessionStaged
    typealias ReadingInfo = SessionReading

    struct PreviewVoice: Equatable {
        let engine: Engine
        let name: String
    }

    enum KeepReady: Int, CaseIterable {
        case halfMinute = 30, minute = 60, fiveMinutes = 300, tenMinutes = 600, quarterHour = 900, always = 0

        var title: String {
            switch self {
            case .halfMinute: "30 sec"
            case .minute: "1 min"
            case .fiveMinutes: "5 min"
            case .tenMinutes: "10 min"
            case .quarterHour: "15 min"
            case .always: "Always"
            }
        }
    }

    struct DownloadFailure: Equatable {
        let engine: Engine
        let message: String
    }

    @ObservationIgnored var showing: ((Bool) -> Void)?
    @ObservationIgnored var began: ((_ app: Bool) -> Void)?
    @ObservationIgnored var jumped: (() -> Void)?
    @ObservationIgnored private let session: PlayerSession
    @ObservationIgnored private let platform: PlayerPlatform
    @ObservationIgnored private let initial: SessionOptions
    private var snapshot: SessionSnapshot?

    var state: State {
        switch snapshot?.status {
        case .idle, nil: .idle
        case .downloading: .downloading
        case .loading: .loading
        case .recognizing: .recognizing
        case .playing: .playing
        case .paused: .paused
        case .failed: snapshot?.failure.map { .failed(Failure($0)) } ?? .idle
        }
    }

    static let speeds: ClosedRange<Float> = 0.5...3

    var speed: Float {
        get { snapshot?.speed ?? initial.speed }
        set { session.setSpeed(speed: newValue) }
    }

    var keepReady: KeepReady {
        get { KeepReady(rawValue: Int(snapshot?.keepSeconds ?? initial.keepSeconds)) ?? .fiveMinutes }
        set { session.keepReady(seconds: UInt32(newValue.rawValue)) }
    }

    var engine: Engine { Engine((snapshot?.voice ?? initial.voice).engine) }
    var voice: String { (snapshot?.voice ?? initial.voice).name }
    var pace: Double? { snapshot?.pace }
    var resumedAt: UInt32? { reading?.resumedAt }
    var download: Double? { snapshot?.download }
    var downloadError: DownloadFailure? {
        snapshot?.downloadError.map { DownloadFailure(engine: Engine($0.engine), message: $0.message) }
    }
    var downloading: Engine? { snapshot?.downloading.map(Engine.init) }
    var downloadingVoice: String? { snapshot?.downloadingVoice }
    var previewing: PreviewVoice? { snapshot?.previewing.map { PreviewVoice(engine: Engine($0.engine), name: $0.name) } }
    var hasRead: Bool { snapshot?.hasRead ?? initial.hasRead }
    var stagingTitle: String? { snapshot?.stagingTitle }
    var staged: StagedFile? { snapshot?.staged }
    var fileError: String? { snapshot?.fileError }
    var reading: ReadingInfo? { snapshot?.reading }
    var isReadingVoicesText: Bool { reading?.typed ?? false }

    init(guide: PermissionGuide) {
        let defaults = UserDefaults.standard
        let engine = Engine(rawValue: defaults.string(forKey: "engine") ?? "") ?? Engine.starting
        let voice = defaults.string(forKey: "voice") ?? engine.defaultVoice
        let keep = KeepReady(rawValue: defaults.object(forKey: "keepReady") as? Int ?? -1) ?? .fiveMinutes
        let speed = defaults.float(forKey: "speed")
        let runtime = Bundle.main.bundleURL.appending(path: "Contents/Frameworks/libonnxruntime.dylib")
        initial = SessionOptions(
            voice: engine.selection(voice), speed: Self.speeds.contains(speed) ? Self.step(speed) : 1,
            keepSeconds: UInt32(keep.rawValue), hasRead: defaults.bool(forKey: "hasRead"),
            positions: defaults.data(forKey: "positions"), phononRoot: PhononVoice.directory.path,
            kittenRoot: KittenSpeech.directory.path, pocketRoot: PocketSpeech.directory.path,
            onnxRuntime: runtime.path
        )
        let events = PlayerEvents()
        session = PlayerSession(options: initial, observer: events)
        platform = PlayerPlatform(session: session, guide: guide)
        events.player = self
    }

    static func step(_ speed: Float) -> Float { sessionSpeedStep(speed: speed) }

    static func supports(_ url: URL) -> Bool {
        guard url.isFileURL else { return false }
        let ext = url.pathExtension.lowercased()
        if ext == "epub" { return true }
        guard let type = UTType(filenameExtension: ext) else { return false }
        return type.conforms(to: .pdf) || type.conforms(to: .epub) || type.conforms(to: .image) || type.conforms(to: .plainText)
    }

    func playPause() { session.playPause() }
    func readOrPause() { session.readShortcut(selection: platform.selection(in: reading?.page)) }
    func readScreenArea() { session.openArea() }
    func readText(_ text: String) { session.readText(text: text) }
    func stop() { session.stop() }
    func nudge(_ delta: Float) { session.nudge(delta: delta) }
    func skip(_ delta: Int) { session.skip(delta: Int32(clamping: delta)) }
    func startOver() { session.startOver() }
    func stageFile(_ url: URL) {
        session.stage(path: url.absoluteString, title: url.deletingPathExtension().lastPathComponent)
    }
    func readStaged(fromStart: Bool = false) { session.readStaged(fromStart: fromStart) }
    func clearStaged() { session.clearStaged() }
    func accessibilityGranted() { session.accessibilityGranted() }
    func openSettings(for permission: Permission) { platform.openSettings(for: permission) }
    var guide: PermissionGuide { platform.guide }

    func choose(_ engine: Engine, _ name: String) {
        session.choose(voice: engine.selection(name), clip: engine.preview(name)?.path)
    }

    func preview(_ engine: Engine, _ name: String) {
        if let clip = engine.preview(name) { session.preview(voice: engine.selection(name), clip: clip.path) }
    }

    func downloadVoice(_ engine: Engine, then name: String? = nil) {
        session.download(engine: engine.session, then: name.map(engine.selection), clip: name.flatMap(engine.preview)?.path)
    }

    func stopPreview() { session.stopPreview() }

    fileprivate func receive(_ event: SessionEvent) {
        switch event {
        case .snapshot(let snapshot):
            let wasShowing = state != .idle
            let defaults = UserDefaults.standard
            if snapshot.speed != speed { defaults.set(snapshot.speed, forKey: "speed") }
            if snapshot.keepSeconds != UInt32(keepReady.rawValue) {
                defaults.set(Int(snapshot.keepSeconds), forKey: "keepReady")
            }
            if snapshot.voice != (self.snapshot?.voice ?? initial.voice) {
                defaults.set(Engine(snapshot.voice.engine).rawValue, forKey: "engine")
                defaults.set(snapshot.voice.name, forKey: "voice")
            }
            if snapshot.hasRead != hasRead { defaults.set(snapshot.hasRead, forKey: "hasRead") }
            self.snapshot = snapshot
            if wasShowing != (state != .idle) { showing?(!wasShowing) }
        case .began(let app): began?(app)
        case .jumped: jumped?()
        case .positions(let data): UserDefaults.standard.set(data, forKey: "positions")
        default: platform.receive(event)
        }
    }
}

@MainActor private final class PlayerEvents: SessionObserver {
    weak var player: Player?

    nonisolated func receive(event: SessionEvent) {
        DispatchQueue.main.async { [self] in player?.receive(event) }
    }
}

private extension Engine {
    init(_ engine: SessionEngine) {
        self = switch engine {
        case .phonon: .phonon
        case .kitten: .kitten
        case .pocket: .pocket
        }
    }

    var session: SessionEngine {
        switch self {
        case .phonon: .phonon
        case .kitten: .kitten
        case .pocket: .pocket
        }
    }

    func selection(_ name: String) -> SessionVoice { SessionVoice(engine: session, name: name) }
}

extension SessionReading {
    var isFile: Bool { file }
    var progress: Double { total > 0 ? min(Double(block) / Double(total), 1) : 0 }
    var percent: Int { Int((progress * 100).rounded()) }
}

extension SessionStaged {
    var progress: Double { total > 0 ? min(Double(start) / Double(total), 1) : 0 }
    var percent: Int { Int((progress * 100).rounded()) }
}
