import AppKit
import ApplicationServices
import BerangCore

/// The readable text of one window, in reading order.
public struct Page {
    public let app: String
    public let window: String
    public let blocks: [Block]
    /// The element that shows the text: the web area, the text area, or the window.
    public let viewport: AXUIElement
    /// What the viewport is scrolled inside. A web area's frame covers the whole page, not the part on screen.
    let clip: AXUIElement?
    /// The block to start reading at: the selected text, the clicked block if it is on screen, or the first block on screen.
    public let start: Int
    public let startPoint: StartPoint
    /// The page's URL or the document's file URL, when the app reports one.
    public let address: String?

    public typealias StartPoint = BerangCore.StartPoint
}

/// A paragraph, heading, or list item.
public struct Block {
    public enum Kind: Sendable { case heading, text }
    public let kind: Kind
    public let text: String
    /// Where each piece of `text` came from, so a spoken word can be located on screen later.
    public let runs: [Run]
}

/// `range` (UTF-16 offsets in `Block.text`) shows the text of `element` starting at `offset` in that element.
public struct Run {
    public let element: AXUIElement
    public let range: Range<Int>
    public let offset: Int
}

public enum GrabError: Error, CustomStringConvertible {
    case notTrusted, noWindow
    /// The focused editor shows no text until the app's screen reader mode is on. How to turn it on.
    case editorHidden(String)

    public var description: String {
        switch self {
        case .notTrusted: "Accessibility access is off for this app. Turn it on in System Settings > Privacy & Security > Accessibility."
        case .noWindow: "The app has no window to read."
        case .editorHidden(let howToShow): howToShow
        }
    }
}

/// Reads the main text of the focused window of `app`, or of the first window whose title starts with `windowTitle`.
public func grab(_ app: NSRunningApplication, windowTitle: String? = nil) throws -> Page {
    let (ax, window) = try window(of: app, titled: windowTitle)
    // WebKit and Chrome build a page's accessibility tree on the first request, so the first read of a page
    // can find only the window, or a page with no text yet. Such a read tries again.
    for attempt in 0... {
        if attempt == 0, let page = readImageFile(in: window, app: app) { return page }
        let source = AXSource()
        let root = source.id(of: window)
        let focused = ax.element(kAXFocusedUIElementAttribute).map(source.id(of:))
        if let focused, let hint = hiddenEditorHint(focused, in: root, source) { throw GrabError.editorHidden(hint) }
        if attempt == 0, let document = findPageDocument(source: source, root: root), document.kind != .web,
           let page = readPDFFile(source.element(document.node), in: window, app: app) { return page }
        let reading = readPage(source: source, root: root, focused: focused)
        let blocks = reading.blocks.map { Block($0) { source.element($0) } }
        if (reading.viewport != root && !blocks.isEmpty) || attempt == 3 || blocks.reduce(0, { $0 + $1.text.utf16.count }) >= 200 {
            let viewport = source.element(reading.viewport)
            let clip = scrollArea(around: viewport) ?? window
            let start = startBlock(blocks, in: reading.viewportKind, viewport: viewport, clip: clip)
            return Page(app: app.localizedName ?? "", window: window.string(kAXTitleAttribute) ?? "", blocks: blocks,
                        viewport: viewport, clip: clip, start: Int(start.block), startPoint: start.point,
                        address: address(window, viewport))
        }
        Thread.sleep(forTimeInterval: 0.25)
    }
    fatalError("unreachable")
}

extension Block {
    /// A block the core read, with the element each of its runs shows.
    init(_ block: PageBlock, element: (UInt32) -> AXUIElement) {
        self.init(kind: block.kind == .heading ? .heading : .text, text: block.text, runs: block.runs.map {
            Run(element: element($0.node), range: Int($0.start)..<Int($0.end), offset: Int($0.offset))
        })
    }
}

/// How to show the text of a focused editor that keeps it out of the accessibility tree, as code editors such as
/// VS Code and Google Docs do until asked. VS Code says how.
private func hiddenEditorHint(_ focused: UInt32, in window: UInt32, _ source: AXSource) -> String? {
    let node = source.node(id: focused)
    guard node.role == .textArea, (node.value ?? "").isEmpty else { return nil }
    if let hint = source.element(focused).string(kAXDescriptionAttribute), hint.localizedCaseInsensitiveContains("screen reader") { return hint }
    if let document = findPageDocument(source: source, root: window), document.kind != .pdfPages,
       let url = source.url(id: document.node).flatMap(URL.init(string:)), url.host() == "docs.google.com", url.path().hasPrefix("/document/") {
        return "In Google Docs, choose Tools > Accessibility, turn on screen reader support and braille support, then press play again."
    }
    return nil
}

/// Copies the window that `grab` would read, for tests that run without the app. See `read(saved:)`.
public func save(_ app: NSRunningApplication, windowTitle: String? = nil) throws -> String {
    let (ax, window) = try window(of: app, titled: windowTitle)
    let source = AXSource()
    let root = source.id(of: window)
    return snapshotPage(source: source, root: root, focused: ax.element(kAXFocusedUIElementAttribute).map(source.id(of:)))
}

/// Reads a saved window the way `grab` reads a live one. The blocks' runs show no element.
public func read(saved json: String) throws -> [Block] {
    let nowhere = AXUIElementCreateSystemWide()
    return try readSavedPage(json: json).blocks.map { Block($0) { _ in nowhere } }
}

/// Blocks as Markdown: headings start with "# ", and a blank line separates blocks.
public func markdown(_ blocks: [Block]) -> String {
    blocks.map { $0.kind == .heading ? "# \($0.text)" : $0.text }.joined(separator: "\n\n") + "\n"
}

/// The window's document, or the web area's URL, without a #fragment so every section of a page shares one address.
func address(_ window: AXUIElement, _ viewport: AXUIElement) -> String? {
    let url = (window.get("AXDocument") as? String).flatMap(URL.init(string:)) ?? viewport.get("AXURL") as? URL
    guard let url, var parts = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return nil }
    parts.fragment = nil
    return parts.string
}

func scrollArea(around element: AXUIElement) -> AXUIElement? {
    var parent = element.element(kAXParentAttribute)
    for _ in 0..<4 {
        guard let p = parent else { return nil }
        if p.string(kAXRoleAttribute) == kAXScrollAreaRole { return p }
        parent = p.element(kAXParentAttribute)
    }
    return nil
}

private func window(of app: NSRunningApplication, titled title: String?) throws -> (app: AXUIElement, window: AXUIElement) {
    guard AXIsProcessTrusted() else { throw GrabError.notTrusted }
    let ax = AXUIElementCreateApplication(app.processIdentifier)
    AXUIElementSetMessagingTimeout(ax, 1)
    // Electron apps build their accessibility tree only when asked. Chrome builds a page's tree once a client asks
    // for the application's role, as screen readers do.
    AXUIElementSetAttributeValue(ax, "AXManualAccessibility" as CFString, kCFBooleanTrue)
    _ = ax.string(kAXRoleAttribute)
    // A locked screen or a broken app can report the application itself as its window.
    let isWindow = { (w: AXUIElement) in w.string(kAXRoleAttribute) == kAXWindowRole }
    let window: AXUIElement? = if let title {
        (ax.get(kAXWindowsAttribute) as? [AXUIElement])?.first { isWindow($0) && ($0.string(kAXTitleAttribute) ?? "").hasPrefix(title) }
    } else {
        [kAXFocusedWindowAttribute, kAXMainWindowAttribute].lazy.compactMap { ax.element($0) }.first(where: isWindow)
    }
    guard let window else { throw GrabError.noWindow }
    return (ax, window)
}
