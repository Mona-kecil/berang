import BerangCore
import Foundation
import Testing
@testable import Timeline

private func bursts(_ starts: [Double], length: Double, total: Double) -> [Float] {
    (0..<Int(total * 24_000)).map { i in
        let t = Double(i) / 24_000
        return starts.contains { t >= $0 && t < $0 + length } ? Float(sin(2 * .pi * 220 * t)) * 0.5 : 0
    }
}

@Test func hearsTheChunkAndWordPlayingAtASample() {
    let text = "One two three. Four five six."
    let chunks = prepare(text: text, urls: .domain)
    #expect(chunks.count == 2)
    var timeline = Timeline()
    #expect(timeline.heard(at: 0) == nil)
    timeline.append(block: 0, chunk: chunks[0], start: 1000)
    timeline.timeLast(bursts([0.2, 0.7, 1.2], length: 0.35, total: 1.8), sampleRate: 24_000)
    timeline.append(block: 1, chunk: chunks[1], start: 1000 + 43_200)
    let word = { (sample: Int) -> String? in
        timeline.heard(at: sample)?.word.map { (text as NSString).substring(with: NSRange($0)) }
    }
    #expect(timeline.heard(at: 999) == nil)
    #expect(timeline.heard(at: 1000)?.block == 0)
    #expect(word(1000) == nil)
    #expect(word(1000 + 24_000 * 3 / 10) == "One")
    #expect(word(1000 + 24_000 * 8 / 10) == "two")
    #expect(word(1000 + 24_000 * 13 / 10) == "three.")
    let second = timeline.heard(at: 1000 + 43_200)
    #expect(second?.block == 1 && second?.chunk == chunks[1])
    #expect(second?.word == nil)
}
