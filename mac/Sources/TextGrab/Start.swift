import ApplicationServices
import BerangCore

/// Where to start reading `blocks`, shown by `viewport`: a web area, a text area, or a window.
func startBlock(_ blocks: [Block], in kind: ViewportKind, viewport: AXUIElement, clip: AXUIElement?) -> Start {
    switch kind {
    case .document: webStart(blocks, viewport, clip)
    case .textArea: textAreaStart(blocks, viewport)
    case .window: Start(block: 0, point: .screen)
    }
}

private func webStart(_ blocks: [Block], _ web: AXUIElement, _ clip: AXUIElement?) -> Start {
    guard let screen = visibleFrame(of: web, in: clip) else { return Start(block: 0, point: .screen) }
    return BerangCore.webStart(count: UInt32(blocks.count), screen: Rect(screen), selection: webSelection(blocks, web),
                               extents: BlockFrames(blocks))
}

/// Where the blocks of a page are drawn, asked for as the core needs it.
private final class BlockFrames: BlockExtents, @unchecked Sendable {
    let blocks: [Block]
    init(_ blocks: [Block]) { self.blocks = blocks }

    func extent(block: UInt32) -> Rect? { blocks[Int(block)].extent.map(Rect.init) }
}

extension Rect {
    init(_ r: CGRect) { self.init(x: r.minX, y: r.minY, width: r.width, height: r.height) }
}

extension Block {
    /// From the first run's top to the last run's bottom: two lookups, where `frame` asks every run.
    fileprivate var extent: CGRect? {
        guard let first = runs.first?.frame else { return nil }
        return runs.count > 1 ? runs[runs.count - 1].frame.map(first.union) ?? first : first
    }
}

private func webSelection(_ blocks: [Block], _ web: AXUIElement) -> Selection? {
    webSelected(blocks, web).map { $0.text.isEmpty ? .caret(block: UInt32($0.block)) : .range(block: UInt32($0.block)) }
}

/// The block a web area's selection starts in, among `blocks`, and the selected text, empty for a caret.
private func webSelected(_ blocks: [Block], _ web: AXUIElement) -> (block: Int, text: String)? {
    guard let range = web.get("AXSelectedTextMarkerRange"), CFGetTypeID(range) == AXTextMarkerRangeGetTypeID(),
          let element = web.get("AXUIElementForTextMarker", AXTextMarkerRangeCopyStartMarker(range as! AXTextMarkerRange)),
          CFGetTypeID(element) == AXUIElementGetTypeID()
    else { return nil }
    // The marker can name the text element or one of its parents, such as a link.
    var candidate: AXUIElement? = (element as! AXUIElement)
    for _ in 0..<4 {
        guard let e = candidate else { break }
        if let block = blocks.firstIndex(where: { $0.runs.contains { CFEqual($0.element, e) } }) {
            return (block, web.get("AXStringForTextMarkerRange", range) as? String ?? "")
        }
        candidate = e.element(kAXParentAttribute)
    }
    return nil
}

/// Text selected in a page Berang copied: the block it starts in and the text.
public struct Selected: Equatable, Sendable {
    public let block: Int
    public let text: String
}

/// The text selected now in `page`, as Berang copied it, or nil when none is. The page is asked, not the window in
/// front. A selection on a page that has changed since, by a followed link or in another tab, is in none of the
/// copy's elements, so it is nil too (model/Jump.tla, AskReadPage).
public func selected(in page: Page) -> Selected? {
    let viewport = page.viewport
    switch viewport.string(kAXRoleAttribute) {
    case kAXTextAreaRole:
        guard let r = textRange(viewport, kAXSelectedTextRangeAttribute), r.length > 0,
              let text = viewport.get(kAXSelectedTextAttribute) as? String, !text.isEmpty else { return nil }
        return Selected(block: Int(textAreaLine(lineOffsets: lineOffsets(page.blocks), location: r.location)), text: text)
    case "AXWebArea", _ where AXSource.purpose(viewport.string(kAXSubroleAttribute)) == .pdfPages:
        guard let s = webSelected(page.blocks, viewport), !s.text.isEmpty else { return nil }
        return Selected(block: s.block, text: s.text)
    default:
        return nil
    }
}

/// Detects edits to a text area and navigation in a web area that reused its Accessibility element.
public func selectionVersion(in page: Page) -> Int? {
    switch page.viewport.string(kAXRoleAttribute) {
    case kAXTextAreaRole: page.viewport.string(kAXValueAttribute)?.hashValue
    case "AXWebArea": (page.viewport.get("AXURL") as? URL)?.hashValue
    default: nil
    }
}

/// A text area's lines are its blocks; each block's first run starts at its line's offset.
private func lineOffsets(_ blocks: [Block]) -> [UInt32] {
    blocks.map { UInt32(clamping: $0.runs.first?.offset ?? 0) }
}

private func textRange(_ area: AXUIElement, _ attribute: String) -> BerangCore.TextRange? {
    guard let v = area.get(attribute), CFGetTypeID(v) == AXValueGetTypeID() else { return nil }
    var r = CFRange()
    guard AXValueGetValue(v as! AXValue, .cfRange, &r) else { return nil }
    return BerangCore.TextRange(location: UInt32(clamping: r.location), length: UInt32(clamping: r.length))
}

private func textAreaStart(_ blocks: [Block], _ area: AXUIElement) -> Start {
    BerangCore.textAreaStart(lineOffsets: lineOffsets(blocks), visible: textRange(area, kAXVisibleCharacterRangeAttribute),
                             selected: textRange(area, kAXSelectedTextRangeAttribute))
}
