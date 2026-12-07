import AVFoundation
import AppKit
import BerangCore
import TextGrab

/// macOS services requested by the session. AppKit and AX objects stay on the main actor.
@MainActor final class PlayerPlatform {
    let guide: PermissionGuide
    private let session: PlayerSession
    private let highlight = Highlight()
    private var target = NSWorkspace.shared.frontmostApplication
    private var page: (id: UInt64, copy: Page, version: Int?)?
    private var capture: Task<Void, Never>?
    private var parse: Task<Void, Never>?
    private var clip: AVAudioPlayer?
    private var clipDelegate: ClipDelegate?

    init(session: PlayerSession, guide: PermissionGuide) {
        self.session = session
        self.guide = guide
        NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main
        ) { [weak self] note in
            let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
            MainActor.assumeIsolated {
                if let app, app.processIdentifier != ProcessInfo.processInfo.processIdentifier,
                   app.bundleIdentifier != "com.apple.systempreferences" { self?.target = app }
            }
        }
    }

    /// Asks the copied page for its selection, as Jump.tla's AskReadPage requires.
    func selection(in id: UInt64?) -> SessionSelection? {
        guard let page, page.id == id else { return nil }
        guard let selection = selection(in: page.copy, id: page.id),
              selectionVersion(in: page.copy) == page.version else { return nil }
        return selection
    }

    func openSettings(for permission: Permission) {
        if permission == .accessibility, AXIsProcessTrusted() {
            session.accessibilityGranted()
        } else {
            guide.show(permission)
        }
    }

    func receive(_ event: SessionEvent) {
        switch event {
        case .authorize(let id, let source): authorize(source, id: id)
        case .capture(let id, let source): capture(source, id: id)
        case .cancelCapture: capture?.cancel()
        case .parse(let id, let path): parse(path, id: id)
        case .cancelParse: parse?.cancel()
        case .playClip(let id, let path): playClip(path, id: id)
        case .stopClip(let id):
            stopClip()
            session.clipFinished(id: id, played: true)
        case .scroll(let id, let block):
            if let page, page.id == id { page.copy.blocks[Int(block)].scrollToVisible() }
        case .highlight(let id, let block, let sentence, let word):
            if let page, page.id == id {
                highlight.show(page.copy, block: Int(block), sentence: sentence.range, word: word?.range)
            }
        case .hideHighlight: highlight.hide()
        case .discardPage: page = nil
        case .snapshot, .began, .jumped, .positions: break
        }
    }

    private func authorize(_ source: SessionSource, id: UInt64) {
        let error: (any Error)?
        switch source {
        case .window where !AXIsProcessTrusted(), .windowRequest where !AXIsProcessTrusted():
            guide.show(.accessibility)
            error = GrabError.notTrusted
        case .area where !CGPreflightScreenCaptureAccess():
            askForScreenRecording()
            error = ScreenAreaError.notAllowed
        default: error = nil
        }
        session.authorized(id: id, error: error.map(failure))
    }

    private func askForScreenRecording() {
        guard !UserDefaults.standard.bool(forKey: "askedScreenRecording") else { return }
        UserDefaults.standard.set(true, forKey: "askedScreenRecording")
        guide.show(.screenRecording)
    }

    private func capture(_ source: SessionSource, id: UInt64) {
        capture = Task { [weak self] in
            guard let self else { return }
            do {
                switch source {
                case .window, .windowRequest: try await captureWindow(id: id)
                case .area: try await captureArea(id: id)
                }
            } catch {
                guard !Task.isCancelled else { return }
                session.captured(id: id, page: nil, error: failure(error))
            }
        }
    }

    private func captureWindow(id: UInt64) async throws {
        guard let target else { throw ReadingError(description: "Open a page to read, then press play.") }
        var copy = try grab(target)
        if copy.blocks.isEmpty, let frame = copy.viewportFrame {
            guard CGPreflightScreenCaptureAccess() else {
                askForScreenRecording()
                throw ScreenAreaError.drawnText(app: copy.app)
            }
            session.recognizing(id: id)
            // Let the recognizing snapshot reach the player before running Vision.
            copy = copy.with(try await readScreen(frame))
        }
        guard !copy.blocks.isEmpty else { throw ReadingError(description: "\(copy.app) shows no text to read.") }
        let key = copy.address ?? target.bundleIdentifier.map { "\($0) \(copy.window)" }
        let title = copy.window.isEmpty ? copy.app : copy.window
        let subtitle = copy.window.isEmpty ? nil : copy.app
        deliver(copy, id: id, title: title, subtitle: subtitle, key: key,
                resume: copy.startPoint == .screen && copy.start == 0)
    }

    private func captureArea(id: UInt64) async throws {
        guard let file = try await captureScreenArea() else {
            if !Task.isCancelled { session.captured(id: id, page: nil, error: nil) }
            return
        }
        session.recognizing(id: id)
        let copy = try await recognizeScreenArea(file)
        deliver(copy, id: id, title: "Screen area")
    }

    private func deliver(
        _ copy: Page, id: UInt64, title: String, subtitle: String? = nil, key: String? = nil, resume: Bool = false
    ) {
        guard !Task.isCancelled else { return }
        page = (id, copy, selectionVersion(in: copy))
        session.captured(id: id, page: SessionPage(
            title: title, subtitle: subtitle, key: key, blocks: copy.blocks.map(\.text),
            start: UInt32(clamping: copy.start), resume: resume, selection: selection(in: copy, id: id)
        ), error: nil)
    }

    private func selection(in copy: Page, id: UInt64) -> SessionSelection? {
        selected(in: copy).map { SessionSelection(page: id, block: UInt32(clamping: $0.block), text: $0.text) }
    }

    private func parse(_ path: String, id: UInt64) {
        guard let url = URL(string: path), Player.supports(url) else {
            session.staged(id: id, page: nil, error: "Berang reads PDF, EPUB, images, and plain text.")
            return
        }
        parse = Task { [session] in
            let file = await Task.detached(priority: .userInitiated) { parseFile(url) }.value
            guard !Task.isCancelled else { return }
            let page = file.map { file in
                SessionPage(title: file.title, subtitle: nil, key: file.address, blocks: file.blocks.map(\.text),
                            start: UInt32(clamping: file.start), resume: true, selection: nil)
            }
            session.staged(id: id, page: page, error: "Berang can't read \(url.lastPathComponent).")
        }
    }

    private func playClip(_ path: String, id: UInt64) {
        stopClip()
        guard let player = try? AVAudioPlayer(contentsOf: URL(filePath: path)) else {
            session.clipFinished(id: id, played: false)
            return
        }
        let delegate = ClipDelegate(id: id) { [weak self] in
            DispatchQueue.main.async {
                guard let self, self.clipDelegate?.id == id else { return }
                self.stopClip()
                self.session.clipFinished(id: id, played: true)
            }
        }
        clip = player
        clipDelegate = delegate
        player.delegate = delegate
        if !player.play() {
            stopClip()
            session.clipFinished(id: id, played: false)
        }
    }

    private func stopClip() {
        clip?.stop()
        clip = nil
        clipDelegate = nil
    }

    private func failure(_ error: Error) -> SessionFailure {
        let permission: SessionPermission? = switch error {
        case GrabError.notTrusted: .accessibility
        case ScreenAreaError.notAllowed, ScreenAreaError.drawnText: .screenRecording
        default: nil
        }
        let transient = if case ScreenAreaError.noText = error { true } else { false }
        return SessionFailure(message: String(describing: error), permission: permission, transient: transient)
    }
}

private struct ReadingError: Error, CustomStringConvertible {
    let description: String
}

private final class ClipDelegate: NSObject, AVAudioPlayerDelegate, Sendable {
    let id: UInt64
    let finished: @Sendable () -> Void

    init(id: UInt64, finished: @escaping @Sendable () -> Void) {
        self.id = id
        self.finished = finished
    }

    func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) { finished() }
}


private extension SourceSpan {
    var range: Range<Int> { Int(start)..<Int(end) }
}
