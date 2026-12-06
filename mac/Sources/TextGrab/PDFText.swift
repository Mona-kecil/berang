import AppKit
import BerangCore
import PDFKit

// A PDF's text comes from the file: Preview's accessibility tree leaves out the text around links.

/// Each page's lines, in the order the PDF stores its text, which is reading order for most documents.
/// Pages are read on up to four threads, each with its own copy of the document.
public func pdfLines(_ url: URL) -> (lines: [[PdfLine]], heights: [Double])? {
    guard let count = PDFDocument(url: url)?.pageCount, count > 0 else { return nil }
    let workers = min(4, count)
    var lines = [[PdfLine]](repeating: [], count: count), heights = [Double](repeating: 0, count: count)
    lines.withUnsafeMutableBufferPointer { lines in
        heights.withUnsafeMutableBufferPointer { heights in
            nonisolated(unsafe) let (lines, heights) = (lines, heights)
            DispatchQueue.concurrentPerform(iterations: workers) { w in
                guard let doc = PDFDocument(url: url) else { return }
                for i in stride(from: w, to: count, by: workers) {
                    guard let page = doc.page(at: i) else { continue }
                    let box = page.bounds(for: .mediaBox)
                    heights[i] = box.height
                    lines[i] = (page.selection(for: box)?.selectionsByLine() ?? []).compactMap { line in
                        guard let text = line.string, !text.isEmpty else { return nil }
                        let b = line.bounds(for: page)
                        return PdfLine(text: text, x: b.minX - box.minX, y: b.minY - box.minY, width: b.width, height: b.height)
                    }
                }
            }
        }
    }
    return (lines, heights)
}

/// The blocks of the PDF at `url`, or nil when it is not a PDF.
public func readPDF(_ url: URL) -> [Block]? {
    pdfLines(url).map { pdfParagraphs(pages: $0.lines, heights: $0.heights, sizedLines: true).map(\.block) }
}

extension PdfParagraph {
    public var block: Block { Block(kind: kind == .heading ? .heading : .text, text: text, runs: []) }
}

/// Reads a PDF saved with its lines, as `readPDF` reads the file.
public func read(savedPDF json: String) throws -> [Block] {
    try readSavedPdf(json: json).map(Block.init(file:))
}

/// A PDF that Preview or Safari shows from a file, read from the file. Nil for other windows, and for a PDF
/// from the web, which is read from the accessibility tree.
func readPDFFile(_ document: AXUIElement, in window: AXUIElement, app: NSRunningApplication) -> Page? {
    guard let address = address(window, document), let url = URL(string: address), url.isFileURL,
          let pdf = pdfLines(url) else { return nil }
    let paragraphs = pdfParagraphs(pages: pdf.lines, heights: pdf.heights, sizedLines: true)
    let clip = scrollArea(around: document) ?? window
    let pages = (document.get(kAXChildrenAttribute) as? [AXUIElement] ?? []).filter { $0.string(kAXRoleAttribute) == "AXPage" }
    let start = visibleFrame(of: document, in: clip).map { pdfStart(paragraphs, pages: pages, heights: pdf.heights, screen: $0) } ?? 0
    return Page(app: app.localizedName ?? "", window: window.string(kAXTitleAttribute) ?? "", blocks: paragraphs.map(\.block),
                viewport: document, clip: clip, start: start, startPoint: .screen, address: address)
}

/// The first index in `0..<count` for which `isAbove` is false. `isAbove` holds for a prefix of the indices.
private func firstIndex(_ count: Int, notWhere isAbove: (Int) -> Bool) -> Int {
    var low = 0, high = count
    while low < high {
        let mid = (low + high) / 2
        if isAbove(mid) { low = mid + 1 } else { high = mid }
    }
    return low
}

/// The first paragraph at or below the top of `screen`, found from where the app shows each page.
private func pdfStart(_ paragraphs: [PdfParagraph], pages: [AXUIElement], heights: [Double], screen: CGRect) -> Int {
    let frame = { (p: Int) in pages[p].get("AXFrame").flatMap(rect) }
    let p = firstIndex(pages.count) { (frame($0)?.maxY ?? 0) <= screen.minY }
    guard p < pages.count, let f = frame(p), heights.indices.contains(p), case let height = heights[p], height > 0 else { return 0 }
    // How far down the page the screen's top edge is, in the page's points.
    let offset = (screen.minY - f.minY) * height / f.height
    return paragraphs.firstIndex { Int($0.page) > p || Int($0.page) == p && $0.top >= offset - 2 } ?? 0
}
