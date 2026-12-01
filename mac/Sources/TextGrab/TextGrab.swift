import AppKit
import ApplicationServices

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

    public enum StartPoint: Sendable { case selection, click, screen }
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
        let root = Node(window)
        let focused = ax.element(kAXFocusedUIElementAttribute).map(Node.init)
        if let focused, let hint = hiddenEditorHint(focused, in: root) { throw GrabError.editorHidden(hint) }
        if attempt == 0, let document = root.document, document.role != "AXWebArea" || document.chromePDFPages != nil,
           let page = readPDFFile(document.element, in: window, app: app) { return page }
        let (blocks, viewport) = read(root, focused: focused)
        if (viewport !== root && !blocks.isEmpty) || attempt == 3 || blocks.reduce(0, { $0 + $1.text.utf16.count }) >= 200 {
            let clip = scrollArea(around: viewport.element) ?? window
            let start = startBlock(blocks, in: viewport.element, clip: clip)
            return Page(app: app.localizedName ?? "", window: window.string(kAXTitleAttribute) ?? "", blocks: blocks,
                        viewport: viewport.element, clip: clip, start: start.block, startPoint: start.point,
                        address: address(window, viewport.element))
        }
        Thread.sleep(forTimeInterval: 0.25)
    }
    fatalError("unreachable")
}

/// How to show the text of a focused editor that keeps it out of the accessibility tree, as code editors such as
/// VS Code and Google Docs do until asked. VS Code says how.
private func hiddenEditorHint(_ focused: Node, in window: Node) -> String? {
    guard focused.role == "AXTextArea", (focused.value ?? "").isEmpty else { return nil }
    if let hint = focused.element.string(kAXDescriptionAttribute), hint.localizedCaseInsensitiveContains("screen reader") { return hint }
    if let url = window.document?.url.flatMap(URL.init(string:)), url.host() == "docs.google.com", url.path().hasPrefix("/document/") {
        return "In Google Docs, choose Tools > Accessibility, turn on screen reader support and braille support, then press play again."
    }
    return nil
}

/// Copies the window that `grab` would read, for tests that run without the app. See `read(saved:)`.
public func save(_ app: NSRunningApplication, windowTitle: String? = nil) throws -> SavedNode {
    let (ax, window) = try window(of: app, titled: windowTitle)
    return SavedNode(Node(window), focused: ax.element(kAXFocusedUIElementAttribute), depth: 80)
}

/// Reads a saved window the way `grab` reads a live one.
public func read(saved window: SavedNode) -> [Block] {
    let root = Node(saved: window)
    var focused: Node?
    root.visit(depth: 80) { n in
        if n.saved?.focused == true { focused = n }
        return focused == nil
    }
    return read(root, focused: focused).blocks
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

private func read(_ window: Node, focused: Node?) -> (blocks: [Block], viewport: Node) {
    var reader = Reader()
    // A focused editor with text, such as a code editor in an Electron app, is what the user is reading.
    if let focused, focused.role == "AXTextArea", !(focused.value ?? "").isEmpty {
        reader.readTextArea(focused)
        return (reader.blocks, focused)
    }
    let document = window.document
    if let document, document.role != "AXWebArea" {
        reader.readPages(document.children.filter { $0.role == "AXPage" })
        return (reader.blocks, document)
    }
    if let document, let pages = document.chromePDFPages {
        reader.readPages(pages, chrome: true)
        return (reader.blocks, document)
    }
    if let web = document {
        // One article is the content (a post, a README). Several articles are a feed, read whole from main.
        var main: Node?, articles: [Node] = []
        web.visit(depth: 40) { n in
            if n.subrole == "AXLandmarkMain" && main == nil { main = n }
            if n.subrole == "AXDocumentArticle" { articles.append(n); return false }
            return !n.isSkipped
        }
        reader.web = true
        reader.layoutTables = main == nil && articles.isEmpty
        reader.walk(articles.count == 1 ? articles[0] : main ?? web)
        return (reader.blocks, web)
    }
    if let area = textArea(in: window), !(area.value ?? "").isEmpty {
        reader.readTextArea(area)
        return (reader.blocks, area)
    }
    reader.walk(window)
    return (reader.blocks, window)
}

/// The text area holding the most text.
private func textArea(in window: Node) -> Node? {
    var best: Node?
    window.visit(depth: 30) { n in
        if n.role == "AXTextArea", let v = n.value, v.utf16.count > (best?.value?.utf16.count ?? 0) { best = n }
        return n.role != "AXTextArea"
    }
    return best
}

/// Subtrees a listener never wants read: site chrome, controls, images, and tables.
private let skippedSubroles: Set = [
    "AXLandmarkNavigation", "AXLandmarkBanner", "AXLandmarkContentInfo", "AXLandmarkSearch",
    "AXLandmarkForm", "AXLandmarkComplementary", "AXApplicationDialog", "AXApplicationAlertDialog",
    // A note: the hatnote that points to another article ("For other uses, see ...", "Main article: ...").
    "AXDocumentNote",
]
private let skippedRoles: Set = [
    "AXListMarker", "AXButton", "AXPopUpButton", "AXMenuButton", "AXTextField", "AXTextArea", "AXCheckBox", "AXRadioButton",
    "AXComboBox", "AXMenu", "AXMenuBar", "AXToolbar", "AXImage", "AXTable", "AXScrollBar", "AXSlider", "AXTabGroup",
]

/// Class names of ad slots.
private let adClasses: Set = ["ad", "ads", "advert", "advertisement", "adsbygoogle", "ad-slot", "ad-container", "ad-wrapper", "ad-unit", "sponsored"]

/// The class MediaWiki gives what a page leaves out of print: the tagline under the title, and the portal and
/// sister project boxes.
private let unprintedClass = "noprint"

/// The classes of the div that MediaWiki puts each page indicator in, such as a page's coordinates or its quality badge.
/// Wikipedia's article wrapper has more classes, but some wikis wrap the article in this one alone, so a div that
/// holds headings or paragraphs is read.
private let pageIndicatorClasses = ["mw-parser-output"]

/// The class of the group that MediaWiki puts a section heading in, along with the heading's "edit" links.
private let sectionHeadingClass = "mw-heading"

/// The class of the icon cell that comes before the text of a notice box on French Wikipedia.
private let noticeIconClass = "bandeau-icone"

/// What browsers call a figure. The name is localized; WebKit's comes from WebCore's strings.
private let figureNames: Set = {
    let webCore = Bundle(path: "/System/Library/Frameworks/WebKit.framework/Frameworks/WebCore.framework")
    return ["figure", webCore?.localizedString(forKey: "figure", value: nil, table: nil) ?? "figure"]
}()

/// Deeper than any real page; only a tree that loops back on itself gets here.
private let maxDepth = 200

/// Section headings that end the readable part of an article.
let backMatter: Set = [
    "references", "notes", "citations", "sources", "bibliography", "footnotes", "external links", "further reading", "see also",
]

struct Reader {
    var blocks: [Block] = []
    var web = false
    /// Read header-less tables. Only pages without a main or article landmark still lay out text with tables.
    var layoutTables = false
    /// Set at the first back-matter heading; nothing after it is read.
    var done = false

    /// An element that directly holds text is one block; everything under it joins that block.
    /// The depth limit stops a tree that loops back on itself.
    mutating func walk(_ node: Node, depth: Int = 0) {
        if done || depth > maxDepth || node.isSkipped && !(layoutTables && node.isLayoutTable) { return }
        let children = node.children
        // Books shows each paragraph of a page as one text element of a web area that has no rendered text.
        if node.role == "AXWebArea", children.contains(where: { $0.role == "AXStaticText" }), node.rendered == nil {
            for child in children {
                if child.role == "AXStaticText", let text = child.value {
                    var block = BlockBuilder()
                    block.append(text, from: child.element, at: 0)
                    blocks += block.build(.text)
                } else {
                    walk(child, depth: depth + 1)
                }
            }
            return
        }
        if node.role == "AXHeading" || children.contains(where: { $0.role == "AXStaticText" }) {
            var block = BlockBuilder(), parts: [BlockBuilder.Part] = []
            block.collect(node, into: &parts)
            parts.append(.text(block))
            let kind: Block.Kind = node.role == "AXHeading" ? .heading : .text
            var built = BlockBuilder.build(kind, parts.compactMap(\.text), rendered: web ? node.rendered : nil).makeIterator()
            for part in parts {
                if done { return }
                switch part {
                case .nested(let n): walk(n, depth: depth + 1)
                case .text:
                    for b in built.next()! {
                        if kind == .heading && backMatter.contains(b.text.lowercased()) { done = true; return }
                        blocks.append(b)
                    }
                }
            }
        } else {
            for child in children { walk(child, depth: depth + 1) }
        }
    }

    mutating func readTextArea(_ area: Node) {
        var offset = 0
        for line in (area.value ?? "").split(separator: "\n", omittingEmptySubsequences: false) {
            var block = BlockBuilder()
            block.append(String(line), from: area.element, at: offset)
            blocks += block.build(.text)
            offset += line.utf16.count + 1
        }
    }
}

struct BlockBuilder {
    /// A skipped piece is text the browser shows but the listener should not hear, such as a caption.
    var pieces: [(element: AXUIElement, text: String, offset: Int, skipped: Bool)] = []

    /// Text gathered up to a list or heading, or the list or heading, which reads as blocks of its own.
    fileprivate enum Part {
        case text(BlockBuilder), nested(Node)
        var text: BlockBuilder? { if case .text(let b) = self { b } else { nil } }
    }

    /// Gathers the text under `node`. A list or heading inside it closes the text gathered so far into `parts`,
    /// then follows it there, so it is read in its place on the page.
    fileprivate mutating func collect(_ node: Node, into parts: inout [Part], depth: Int = 0) {
        if depth > maxDepth { return }
        if node.isSkipped {
            if node.role == kAXGroupRole || node.role == "AXTable" || node.isSkippedByParent, let text = node.rendered { skip(text, from: node.element) }
            return
        }
        if node.role == "AXStaticText", let v = node.value { append(v, from: node.element, at: 0) }
        for child in node.children {
            if child.role == "AXList" || child.role == "AXHeading" {
                parts += [.text(self), .nested(child)]
                self = BlockBuilder()
            } else {
                collect(child, into: &parts, depth: depth + 1)
            }
        }
    }

    mutating func append(_ text: String, from element: AXUIElement, at offset: Int) {
        pieces.append((element, text, offset, false))
    }

    /// Marks where skipped text sits in the rendered text, so a later piece that repeats it, like a
    /// paragraph that starts with its figure's caption, is not matched there.
    mutating func skip(_ text: String, from element: AXUIElement) {
        pieces.append((element, text, 0, true))
    }

    /// `rendered` is the browser's own text for the element. Safari trims the text pieces, so joining
    /// them loses the spaces around links, and neither browser puts line breaks in the pieces.
    func build(_ kind: Block.Kind, rendered: String? = nil) -> [Block] {
        Self.build(kind, [self], rendered: rendered)[0]
    }

    /// The blocks of each builder, from the parts of one element in order. Each is looked for in `rendered`
    /// after the one before it. When most of the pieces are missing from `rendered`, each builder joins its own.
    static func build(_ kind: Block.Kind, _ builders: [BlockBuilder], rendered: String?) -> [[Block]] {
        var start = 0
        let aligned = rendered.map { r in builders.map { $0.align(kind, r, from: &start) } }
        let blocks = if let aligned, aligned.map(\.found).reduce(0, +) >= aligned.map(\.missing).reduce(0, +) {
            aligned.map(\.blocks)
        } else {
            builders.map { b in
                var start = 0
                let joined = b.align(kind, b.pieces.filter { !$0.skipped }.map(\.text).joined(), from: &start)
                return joined.found >= joined.missing ? joined.blocks : []
            }
        }
        return blocks.map { $0.filter { $0.text.contains { $0.isLetter || $0.isNumber } } }
    }

    /// Finds each piece in `source`, in order, then makes one block per line of `source`. Each block spans
    /// its first piece to its last, which drops list markers and nested blocks. A piece the browser does not
    /// show, like a media player's "Elapsed: 0 seconds", is left out. The search starts at `start` and moves it
    /// past the last piece found. `found` and `missing` count the UTF-16 units of the pieces.
    private func align(_ kind: Block.Kind, _ source: String, from start: inout Int) -> (blocks: [Block], found: Int, missing: Int) {
        let hay = Array(squash(source, keepingLines: true).utf16)
        // `beforeSkip` is where the search stood before skipped text moved it on. The browser can put skipped
        // text, like a floated caption, after the next piece, so that piece is searched for from there too.
        var cursor = start, lines: [[Run]] = [], line = -1, newlines = 0, beforeSkip: Int?, found = 0, missing = 0
        for p in pieces {
            let raw = p.text.replacing("\u{FFFC}", with: "")
            let piece = squash(raw)
            if piece.isEmpty { continue }
            if p.skipped {
                if let at = find(Array(piece.utf16), in: hay, from: cursor) {
                    beforeSkip = beforeSkip ?? cursor
                    newlines += hay[cursor..<at + piece.utf16.count].count(where: { $0 == newline })
                    cursor = at + piece.utf16.count
                }
                continue
            }
            let needle = Array(piece.utf16)
            if let start = beforeSkip, find(needle, in: hay, from: cursor) == nil {
                newlines -= hay[start..<cursor].count(where: { $0 == newline })
                cursor = start
            }
            beforeSkip = nil
            guard let at = find(needle, in: hay, from: cursor) else {
                missing += needle.count
                continue
            }
            found += needle.count
            let lead = raw.utf16.count - raw.drop(while: \.isWhitespace).utf16.count
            let run = Run(element: p.element, range: at..<at + piece.utf16.count, offset: p.offset + lead)
            newlines += hay[cursor..<at].count(where: { $0 == newline })
            if newlines == line { lines[lines.count - 1].append(run) } else { lines.append([run]); line = newlines }
            cursor = run.range.upperBound
        }
        start = cursor
        let blocks = lines.map { runs in
            let start = runs[0].range.lowerBound, end = runs[runs.count - 1].range.upperBound
            let text = String(decoding: hay[start..<end].map { $0 == newline ? space : $0 }, as: UTF16.self)
            return Block(kind: kind, text: text, runs: runs.map {
                Run(element: $0.element, range: $0.range.lowerBound - start..<$0.range.upperBound - start, offset: $0.offset)
            })
        }
        return (blocks, found, missing)
    }
}

private let newline = UInt16(UInt8(ascii: "\n")), space = UInt16(UInt8(ascii: " "))

/// Collapses each whitespace run to one space (or one newline, if it holds one and `keepingLines`) and trims.
private func squash(_ s: String, keepingLines: Bool = false) -> String {
    var out = "", gap: Character?
    for c in s where c != "\u{FFFC}" {
        if c.isWhitespace {
            if keepingLines && c.isNewline { gap = "\n" } else if gap == nil { gap = " " }
        } else {
            if let g = gap, !out.isEmpty { out.append(g) }
            gap = nil
            out.append(c)
        }
    }
    return out
}

/// Index of `needle` in `hay` at or after `start`, where a newline in `hay` matches a space.
private func find(_ needle: [UInt16], in hay: [UInt16], from start: Int) -> Int? {
    guard needle.count <= hay.count - start else { return nil }
    outer: for i in start...(hay.count - needle.count) {
        for (j, c) in needle.enumerated() where hay[i + j] != c && !(c == space && hay[i + j] == newline) { continue outer }
        return i
    }
    return nil
}

/// The text a browser renders for `element`, read through WebKit/Chromium text markers.
private func renderedText(_ element: AXUIElement) -> String? {
    // Chromium exposes the range as a plain attribute, WebKit as a parameterized one.
    guard let range = element.get("AXTextMarkerRangeForUIElement")
        ?? element.get("AXTextMarkerRangeForUIElement", element) else { return nil }
    return element.get("AXStringForTextMarkerRange", range) as? String
}

/// One element with the attributes the reader needs, fetched in a single call, or read from a saved copy.
final class Node {
    let element: AXUIElement
    let role: String?
    let subrole: String?
    let value: String?
    let saved: SavedNode?
    private let childElements: [AXUIElement]

    init(_ element: AXUIElement) {
        self.element = element
        let v = element.get([kAXRoleAttribute, kAXSubroleAttribute, kAXValueAttribute, kAXChildrenAttribute])
        role = v[0] as? String
        subrole = v[1] as? String
        value = v[2] as? String
        childElements = v[3] as? [AXUIElement] ?? []
        saved = nil
    }

    /// A saved element has no live counterpart, so `element` is a placeholder.
    init(saved: SavedNode) {
        element = AXUIElementCreateSystemWide()
        role = saved.role
        subrole = saved.subrole
        value = saved.value
        childElements = []
        self.saved = saved
    }

    private(set) lazy var children: [Node] = {
        let nodes = saved.map { ($0.children ?? []).map(Node.init(saved:)) } ?? childElements.map(Node.init)
        // A section heading's group also holds its "edit" links, in every language.
        if group?.classes.contains(sectionHeadingClass) == true {
            for node in nodes where node.role != "AXHeading" { node.isSkippedByParent = true }
        }
        // A notice box on French Wikipedia shows as its icon and then its text, with nothing to mark the text.
        for (icon, text) in zip(nodes, nodes.dropFirst()) where icon.group?.classes.contains(noticeIconClass) == true {
            text.isSkippedByParent = true
        }
        return nodes
    }()
    /// Whether the parent, not the element, shows that the text is not part of the page: an "edit" link beside a
    /// heading, or the text of a notice box.
    fileprivate private(set) var isSkippedByParent = false
    var isSkipped: Bool {
        skippedRoles.contains(role ?? "") || skippedSubroles.contains(subrole ?? "") || isCodeBlock || isFigure || isAd || isUnprinted || isPageIndicator || isSkippedByParent
    }
    /// WebKit marks a `<pre>` as preformatted; Chrome shows it as a group holding only code.
    private var isCodeBlock: Bool {
        subrole == "AXPreformattedStyleGroup"
            || role == "AXGroup" && !children.isEmpty && children.allSatisfy { $0.subrole == "AXCodeStyleGroup" }
    }
    private var isFigure: Bool { figureNames.contains(group?.roleDescription ?? "") }
    private var isAd: Bool { group?.classes.contains { adClasses.contains($0.lowercased()) } ?? false }
    private var isUnprinted: Bool { group?.classes.contains(unprintedClass) ?? false }
    private var isPageIndicator: Bool {
        group?.classes == pageIndicatorClasses && !children.contains { $0.role == "AXHeading" || $0.role == kAXGroupRole }
    }

    /// A group's role description and class names, which mark figures, ad slots, and text a page leaves out of
    /// print. Only groups are asked: asking every element slows a whole-page read by a fifth. A group that holds
    /// text is asked too, because a tagline or a notice is one group of text.
    fileprivate private(set) lazy var group: (roleDescription: String, classes: [String])? = {
        guard role == kAXGroupRole else { return nil }
        if let saved { return (saved.roleDescription ?? "group", saved.classes ?? []) }
        let v = element.get([kAXRoleDescriptionAttribute, "AXDOMClassList"])
        return (v[0] as? String ?? "", v[1] as? [String] ?? [])
    }()
    /// The browser's rendered text, which only blocks in a web area ask for.
    private(set) lazy var rendered: String? = saved == nil ? renderedText(element) : saved?.rendered
    /// A table without column headers, used to lay out a page rather than to hold data.
    var isLayoutTable: Bool { role == "AXTable" && columnHeaders == 0 }
    fileprivate var columnHeaders: Int {
        saved.map { $0.headers ?? 0 } ?? ((element.get("AXColumnHeaderUIElements") as? [AXUIElement]) ?? []).count
    }
    /// Whether the reader would make a block here and so ask for `rendered`.
    fileprivate var startsBlock: Bool { role == "AXHeading" || children.contains { $0.role == "AXStaticText" } }

    /// The pages of the PDF that Chrome's PDF viewer shows in this web area: each is a region of paragraphs.
    var chromePDFPages: [Node]? {
        guard role == "AXWebArea", let viewer = first(depth: 6, where: {
            $0.role == "AXWebArea" && $0.url?.hasPrefix("chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/") == true
        }) else { return nil }
        var pages: [Node] = []
        viewer.visit(depth: 20) { n in
            if n.subrole == "AXLandmarkRegion" { pages.append(n); return false }
            return true
        }
        return pages
    }

    /// A web area's address.
    var url: String? {
        guard role == "AXWebArea" else { return nil }
        return saved.map { $0.url } ?? (element.get("AXURL") as? URL)?.absoluteString
    }

    /// The web area, or the element holding a PDF's pages, whichever is shallowest.
    var document: Node? {
        first(depth: 30) { $0.role == "AXWebArea" || pdfDocumentSubroles.contains($0.subrole ?? "") }
    }

    /// Breadth-first search, so the shallowest match wins.
    func first(depth: Int, where match: (Node) -> Bool) -> Node? {
        var level = [self]
        for _ in 0...depth where !level.isEmpty {
            if let hit = level.first(where: match) { return hit }
            level = level.flatMap(\.children)
        }
        return nil
    }

    /// Depth-first visit; `body` returns whether to descend into the node.
    func visit(depth: Int, _ body: (Node) -> Bool) {
        guard depth >= 0, body(self) else { return }
        for child in children { child.visit(depth: depth - 1, body) }
    }
}

/// A copy of an element and everything under it, with what the reader asks of each element.
public struct SavedNode: Codable, Sendable {
    var role: String?
    var subrole: String?
    var value: String?
    var roleDescription: String?
    var classes: [String]?
    var rendered: String?
    var headers: Int?
    var url: String?
    var focused: Bool?
    var children: [SavedNode]?

    enum CodingKeys: String, CodingKey {
        case role = "r", subrole = "s", value = "v", roleDescription = "d", classes = "k", rendered = "t", headers = "h", url = "u", focused = "f", children = "c"
    }

    fileprivate init(_ node: Node, focused: AXUIElement?, depth: Int) {
        role = node.role
        subrole = node.subrole
        value = node.value
        roleDescription = node.group.flatMap { $0.roleDescription == "group" ? nil : $0.roleDescription }
        classes = node.group.flatMap { $0.classes.isEmpty ? nil : $0.classes }
        rendered = node.startsBlock || node.isSkipped && (node.role == kAXGroupRole || node.role == "AXTable") ? node.rendered : nil
        headers = node.role == "AXTable" ? node.columnHeaders : nil
        url = node.url
        self.focused = focused.map { CFEqual($0, node.element) } == true ? true : nil
        children = depth > 0 && !node.children.isEmpty ? node.children.map { SavedNode($0, focused: focused, depth: depth - 1) } : nil
    }
}

extension AXUIElement {
    func get(_ attribute: String) -> AnyObject? {
        var v: AnyObject?
        return AXUIElementCopyAttributeValue(self, attribute as CFString, &v) == .success ? v : nil
    }

    func get(_ attribute: String, _ parameter: AnyObject) -> AnyObject? {
        var v: AnyObject?
        return AXUIElementCopyParameterizedAttributeValue(self, attribute as CFString, parameter, &v) == .success ? v : nil
    }

    /// Several attributes in one call. A missing one comes back as an error value, which no cast matches.
    func get(_ attributes: [String]) -> [AnyObject?] {
        var out: CFArray?
        AXUIElementCopyMultipleAttributeValues(self, attributes as CFArray, [], &out)
        let v = (out as? [AnyObject]) ?? []
        return attributes.indices.map { $0 < v.count ? v[$0] : nil }
    }

    func string(_ attribute: String) -> String? { get(attribute) as? String }

    func element(_ attribute: String) -> AXUIElement? {
        guard let v = get(attribute), CFGetTypeID(v) == AXUIElementGetTypeID() else { return nil }
        return (v as! AXUIElement)
    }

    var pid: pid_t {
        var p: pid_t = 0
        AXUIElementGetPid(self, &p)
        return p
    }
}
