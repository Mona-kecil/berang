// Speaks text the way Berang does, chunk by chunk, for measuring word timing against a reference.
// usage: berang-say synth <text-file> <dir> [kitten[/voice]]
//                                            Paragraphs are separated by blank lines. Writes one 24 kHz WAV per
//                                            chunk, manifest.json, which lists each WAV with its text, and
//                                            first-word.json: per paragraph, the seconds from its text to its
//                                            first word's sound, on a warm voice. Phonon speaks unless Kitten
//                                            is named (its first-word.json is then empty).
//        berang-say estimate <dir>           Writes estimates.json: each chunk's words with their estimated starts.
//        berang-say previews <dir> [pocket] [kitten]  Writes <dir>/<engine>/<voice>.m4a: each voice saying the
//                                            sample, at one loudness, for the app's preview clips. [pocket] and
//                                            [kitten] are those engines' folders, as Berang installs them.
//        berang-say site <text-file> [<dir> <voice> ...]  Prints the text's chunks as the voice will say them. With
//                                            a directory and voices named, writes <dir>/<voice>.m4a of each reading the text,
//                                            and <dir>/timing.json: the text, each spoken word with its source span
//                                            in UTF-16, and each voice's word starts in seconds, for the website.
//                                            Name a Kitten voice as kitten/<voice>.
//        berang-say kitten <folder> <ref-dir>  Checks the MLX Kitten 2 against kittenml's PyTorch output in
//                                            <ref-dir>/ref.json: the same tokens and style, noise off.
//        berang-say kitten-g2p <g2p-ref.json> <cache>  Compares Misaki's phonemes with kittenml's, sentence by
//                                            sentence; <cache> holds Misaki's downloaded lexicons.
//        berang-say sounds <cases.tsv> [<cache>]  Says each case's text the way Berang does for Kitten, up to its
//                                            phonemes, and prints whether the word sounds as the case says, then
//                                            how many do. <cache> defaults to the lexicons Berang installed.
//        berang-say time <phonon|kitten|pocket> <corpus.json> [pocket-folder]  Times the voice as the app runs it, as
//                                            bench/adapters time the CPU versions, and prints JSON. Run it from its
//                                            build folder, where MLX's shaders are. bench/gpu_vs_cpu.sh calls it.
import BerangCore
import Foundation
import HuggingFace
import Kitten
import MLX
import MLXAudioTTS
import PhononTTS

struct Entry: Codable {
    let wav: String
    let text: String
}

struct Estimate: Codable {
    let wav: String
    let words: [String]
    let starts: [Double]
    let seconds: Double
}

struct SayError: Error, CustomStringConvertible {
    let description: String
}

let args = CommandLine.arguments
let usages = [
    "synth": "synth <text-file> <dir> [kitten[/voice]]",
    "estimate": "estimate <dir>",
    "previews": "previews <dir> [pocket-folder [kitten-folder]]",
    "site": "site <text-file> [<dir> <voice> ...]",
    "kitten": "kitten <folder> <ref-dir>",
    "kitten-g2p": "kitten-g2p <g2p-ref.json> <cache>",
    "sounds": "sounds <cases.tsv> [<cache>]",
    "time": "time <phonon|kitten|pocket> <corpus.json> [pocket-folder]",
]

/// The words of a phoneme string without the punctuation around them. A dash inside a word stays, as Kitten
/// pauses there.
func phonemeWords(_ s: String) -> [Substring] {
    s.split(whereSeparator: \.isWhitespace).map { $0.trimmingCharacters(in: CharacterSet(charactersIn: ",.!?;:—…\"“”()")) }
        .filter { !$0.isEmpty }.map { Substring($0) }
}

/// Prints the command's usage line, or every command's when it has none, and exits.
func usage(_ command: String) -> Never {
    let lines = usages[command].map { [$0] } ?? usages.sorted { $0.key < $1.key }.map(\.value)
    FileHandle.standardError.write(Data(lines.map { "usage: berang-say \($0)\n" }.joined().utf8))
    exit(2)
}

func writeWAV(_ samples: [Float], to url: URL, rate: Int = 24_000) throws {
    var d = Data()
    func put<T: FixedWidthInteger>(_ v: T) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
    d.append(contentsOf: Array("RIFF".utf8)); put(UInt32(36 + samples.count * 2))
    d.append(contentsOf: Array("WAVEfmt ".utf8)); put(UInt32(16)); put(UInt16(1)); put(UInt16(1))
    put(UInt32(rate)); put(UInt32(rate * 2)); put(UInt16(2)); put(UInt16(16))
    d.append(contentsOf: Array("data".utf8)); put(UInt32(samples.count * 2))
    for s in samples { put(Int16(max(-1, min(1, s)) * 32767)) }
    try d.write(to: url)
}

func readWAV(_ url: URL) throws -> [Float] {
    let d = try Data(contentsOf: url)
    return stride(from: 44, to: d.count - 1, by: 2).map { i in
        Float(Int16(bitPattern: UInt16(d[i]) | UInt16(d[i + 1]) << 8)) / 32767
    }
}

/// Writes `samples` as a small AAC clip at -20 dBFS RMS, its peaks held under -1 dBFS, so voices compare by sound
/// and not by loudness.
func writePreview(_ samples: [Float], to url: URL) throws {
    let rms = (samples.reduce(0) { $0 + $1 * $1 } / Float(max(samples.count, 1))).squareRoot()
    let peak = samples.map(abs).max() ?? 1
    let gain = min(0.1 / max(rms, 1e-6), 0.89 / max(peak, 1e-6))
    let wav = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString + ".wav")
    defer { try? FileManager.default.removeItem(at: wav) }
    try writeWAV(samples.map { $0 * gain }, to: wav)
    try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
    let convert = Process()
    convert.executableURL = URL(filePath: "/usr/bin/afconvert")
    convert.arguments = ["-f", "m4af", "-d", "aac", "-b", "32000", wav.path, url.path]
    try convert.run()
    convert.waitUntilExit()
    guard convert.terminationStatus == 0 else { throw PhononError(description: "afconvert failed for \(url.lastPathComponent)") }
}

/// Times an engine the way the app runs it, on bench/corpus.json, sentence by sentence as bench/adapters/common.py
/// does, so the GPU numbers compare with the CPU adapters'. Prints one JSON object.
func time(_ engine: String, corpus: URL, pocketFolder: URL?) async throws {
    struct Corpus: Decodable { let warmup: String; let passages: [Passage]; struct Passage: Decodable { let id: String; let sentences: [String] } }
    let corpus = try JSONDecoder().decode(Corpus.self, from: Data(contentsOf: corpus))
    let loadClock = ContinuousClock.now
    let synth: (String, ([Float]) -> Void) async throws -> Void
    switch engine {
    case "phonon":
        let phonon = try await Phonon.load(models: PhononModels.defaultDirectory, language: .english)
        synth = { text, yield in for try await part in phonon.stream(text) { yield(part) } }
    case "kitten":
        Memory.cacheLimit = 128 * 1024 * 1024
        let misaki = MisakiTextProcessor(cache: Kitten2.lexicons(in: Kitten2.defaultFolder))
        try await misaki.prepare()
        let kitten = try Kitten2.load(folder: Kitten2.defaultFolder)
        // Kitten's pause after each chunk is left out, as the CPU adapter adds none.
        synth = { text, yield in
            try kitten.say(text, voice: "eleanor", misaki: misaki) { part in if part.contains(where: { $0 != 0 }) { yield(part) } }
        }
    case "pocket":
        guard let pocketFolder else { usage("time") }
        Memory.cacheLimit = 256 * 1024 * 1024
        let model = try await TTS.loadModel(modelRepo: pocketFolder.path)
        synth = { text, yield in
            for try await event in model.generateStream(
                text: text, voice: "alba", refAudio: nil, refText: nil, language: nil,
                generationParameters: model.defaultGenerationParameters, streamingInterval: 0.08
            ) { if case .audio(let chunk) = event { yield(chunk.asArray(Float.self)) } }
        }
    default: usage("time")
    }
    let load = ContinuousClock.now - loadClock
    var warm = 0
    try await synth(corpus.warmup) { warm += $0.count }
    guard warm > 0 else { throw SayError(description: "warmup produced no audio") }
    var rows: [[String: Any]] = []
    for passage in corpus.passages {
        let clock = ContinuousClock.now
        var first: Double?, samples = 0, ready: [(ready: Double, audio: Double)] = []
        for sentence in passage.sentences {
            var n = 0
            try await synth(sentence) { part in
                if first == nil, !part.isEmpty { first = (ContinuousClock.now - clock) / .seconds(1) }
                n += part.count
            }
            ready.append(((ContinuousClock.now - clock) / .seconds(1), Double(n) / 24_000))
            samples += n
        }
        let synthS = (ContinuousClock.now - clock) / .seconds(1), audioS = Double(samples) / 24_000
        var playhead = max((first ?? 0) + ready[0].audio, ready[0].ready), stall = 0.0
        for s in ready.dropFirst() {
            stall += max(0, s.ready - playhead)
            playhead = max(playhead, s.ready) + s.audio
        }
        rows.append(["id": passage.id, "first_audio_s": first ?? -1, "synth_s": synthS, "audio_s": audioS,
                     "rtf": synthS / audioS, "stall_s": stall, "empty_sentences": ready.filter { $0.audio < 0.2 }.count])
    }
    var usage = rusage()
    getrusage(RUSAGE_SELF, &usage)
    let out: [String: Any] = ["engine": engine, "load_s": load / .seconds(1), "peak_rss_mb": usage.ru_maxrss / 1_048_576,
                              "passages": rows]
    print(String(decoding: try JSONSerialization.data(withJSONObject: out, options: .sortedKeys), as: UTF8.self))
}

do {
    switch args.count > 1 ? args[1] : "" {
    case "time":
        guard (4 ... 5).contains(args.count) else { usage("time") }
        try await time(args[2], corpus: URL(filePath: args[3]), pocketFolder: args.count == 5 ? URL(filePath: args[4]) : nil)
    case "kitten-g2p":
        guard args.count == 4 else { usage("kitten-g2p") }
        struct Line: Decodable { let text: String; let phonemes: String }
        let lines = try JSONDecoder().decode([Line].self, from: Data(contentsOf: URL(filePath: args[2])))
        let misaki = MisakiTextProcessor(cache: HubCache(cacheDirectory: URL(filePath: args[3])))
        try await misaki.prepare()
        var same = 0
        for line in lines {
            let mine = try misaki.process(text: line.text, language: "en-us")
            if mine == line.phonemes { same += 1 } else { print("- \(line.phonemes)\n+ \(mine)") }
        }
        print("\(same) of \(lines.count) sentences identical")
    case "sounds":
        guard (3 ... 4).contains(args.count) else { usage("sounds") }
        let misaki = MisakiTextProcessor(cache: args.count == 4 ? HubCache(cacheDirectory: URL(filePath: args[3]))
            : Kitten2.lexicons(in: Kitten2.defaultFolder))
        try await misaki.prepare()
        let rows = try String(contentsOf: URL(filePath: args[2]), encoding: .utf8).split(separator: "\n").dropFirst()
        var right = 0
        for row in rows {
            let field = row.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard field.count == 4 else { throw SayError(description: "\(args[2]): want word, sound, text, source: \(row)") }
            let (word, sound, text) = (field[0], field[1], field[2])
            let said = try prepare(text: text, urls: .domain).map { try Kitten2.phonemes($0.text, misaki: misaki) }.joined(separator: " ")
            let (want, got) = (phonemeWords(sound), phonemeWords(said))
            let ok = got.indices.contains { got[$0...].starts(with: want) }
            if ok { right += 1 }
            print(ok ? "ok    \(word)" : "WRONG \(word): want \(sound)\n      \(text)\n      \(said)")
        }
        print("\(right) of \(rows.count) right")
    case "kitten":
        guard args.count == 4 else { usage("kitten") }
        let dir = URL(filePath: args[3])
        struct Reference: Decodable {
            let phonemes: String, tokens: [Int32], durations: [Int32], style: [Float], wav: [Float], f0: [Float], n: [Float], dur_raw: [Float]
        }
        let ref = try JSONDecoder().decode(Reference.self, from: Data(contentsOf: dir.appending(path: "ref.json")))
        Kitten2.noise = false
        let clock = ContinuousClock.now
        let kitten = try Kitten2.load(folder: URL(filePath: args[2]))
        print("loaded in \(ContinuousClock.now - clock), voices: \(kitten.voices.map(\.name).joined(separator: ", "))")
        let mine = kitten.tokens(ref.phonemes)
        print("tokens \(mine == ref.tokens ? "match" : "differ: \(mine) vs \(ref.tokens)")")
        let start = ContinuousClock.now
        let (audio, durations, f0, energy, raw) = kitten.run(ref.tokens, style: MLXArray(ref.style).reshaped([1, -1]), speed: 1)
        let worst = { (a: [Float], b: [Float]) in zip(a, b).map { abs($0 - $1) }.max() ?? -1 }
        print(String(format: "unrounded durations: max difference %.5f", worst(raw, ref.dur_raw)))
        try JSONEncoder().encode(["f0": f0, "n": energy]).write(to: dir.appending(path: "mlx-prosody.json"))
        print(String(format: "F0 %d vs %d values, max difference %.4f; N max difference %.4f", f0.count, ref.f0.count,
                     worst(f0, ref.f0), worst(energy, ref.n)))
        print("synthesized \(audio.count) samples in \(ContinuousClock.now - start) (first call)")
        for _ in 0 ..< 2 {
            let warm = ContinuousClock.now
            _ = kitten.synthesize(ref.tokens, style: MLXArray(ref.style).reshaped([1, -1]), speed: 1)
            print("warm: \(ContinuousClock.now - warm) for \(Double(audio.count) / 24_000) s of audio")
        }
        print("durations \(durations == ref.durations ? "match" : "differ: \(durations) vs \(ref.durations)")")
        let n = min(audio.count, ref.wav.count)
        let diff = zip(audio.prefix(n), ref.wav.prefix(n)).map { abs($0 - $1) }.max() ?? 0
        let dot = zip(audio.prefix(n), ref.wav.prefix(n)).reduce(0) { $0 + $1.0 * $1.1 }
        let norm = (audio.prefix(n).reduce(0) { $0 + $1 * $1 } * ref.wav.prefix(n).reduce(0) { $0 + $1 * $1 }).squareRoot()
        print(String(format: "samples %d vs %d, max difference %.5f, correlation %.6f", audio.count, ref.wav.count, diff, dot / max(norm, 1e-9)))
        try writeWAV(audio, to: dir.appending(path: "mlx.wav"))
        try writeWAV(ref.wav, to: dir.appending(path: "torch.wav"))
    case "previews":
        guard (3 ... 5).contains(args.count) else { usage("previews") }
        let dir = URL(filePath: args[2])
        // Phonon's voices, then Pocket's when its model folder is given.
        let phonon = try await Phonon.load(models: PhononModels.defaultDirectory, language: .english)
        for voice in phonon.voices {
            try await phonon.setVoice(voice)
            var samples: [Float] = []
            for chunk in prepare(text: voiceSampleText(), urls: .domain) { for try await part in phonon.stream(chunk.text) { samples += part } }
            try writePreview(samples, to: dir.appending(path: "phonon/\(voice).m4a"))
        }
        print("phonon: \(phonon.voices.count) voices")
        if args.count > 3 {
            let folder = URL(filePath: args[3])
            let pocket = try await TTS.loadModel(modelRepo: folder.path)
            let names = try FileManager.default.contentsOfDirectory(atPath: folder.appending(path: "embeddings").path)
                .filter { $0.hasSuffix(".safetensors") }.map { String($0.dropLast(".safetensors".count)) }.sorted()
            for voice in names {
                var samples: [Float] = []
                for try await event in pocket.generateStream(
                    text: voiceSampleText(), voice: voice, refAudio: nil, refText: nil, language: nil,
                    generationParameters: pocket.defaultGenerationParameters, streamingInterval: 0.32
                ) {
                    if case .audio(let chunk) = event { samples += chunk.asArray(Float.self) }
                }
                try writePreview(samples, to: dir.appending(path: "pocket/\(voice).m4a"))
            }
            print("pocket: \(names.count) voices")
        }
        if args.count > 4 {
            let folder = URL(filePath: args[4])
            let kitten = try Kitten2.load(folder: folder)
            let misaki = MisakiTextProcessor(cache: Kitten2.lexicons(in: folder))
            try await misaki.prepare()
            for voice in kitten.voices {
                var samples: [Float] = []
                for chunk in prepare(text: voiceSampleText(), urls: .domain) { try kitten.say(chunk.text, voice: voice.key, misaki: misaki) { samples += $0 } }
                try writePreview(samples, to: dir.appending(path: "kitten/\(voice.key).m4a"))
            }
            print("kitten: \(kitten.voices.count) voices")
        }
    case "site":
        guard args.count == 3 || args.count >= 5 else { usage("site") }
        struct Timing: Encodable {
            let text: String
            let say: [String]
            let source: [[Int]]
            var voices: [String: [Double]] = [:]
        }
        let text = try String(contentsOf: URL(filePath: args[2]), encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
        let chunks = prepare(text: text, urls: .domain)
        for chunk in chunks { print("[\(chunk.source.start):\(chunk.source.end)] \(chunk.text)") }
        var timing = Timing(text: text, say: chunks.flatMap { $0.text.split(whereSeparator: \.isWhitespace).map(String.init) },
                            source: chunks.flatMap { $0.words.map { [Int($0.start), Int($0.end)] } })
        let voices = Array(args.dropFirst(4))
        if !voices.isEmpty {
            let dir = URL(filePath: args[3])
            var phonon: Phonon?, kitten: (model: Kitten2, misaki: MisakiTextProcessor)?
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            for name in voices {
                // "kitten/eleanor" is a Kitten voice, as Berang installs Kitten; any other name is a Phonon voice.
                let voice = name.hasPrefix("kitten/") ? String(name.dropFirst("kitten/".count)) : name
                if name.hasPrefix("kitten/") {
                    if kitten == nil {
                        let misaki = MisakiTextProcessor(cache: Kitten2.lexicons(in: Kitten2.defaultFolder))
                        try await misaki.prepare()
                        kitten = (try Kitten2.load(folder: Kitten2.defaultFolder), misaki)
                    }
                    let known = kitten!.model.voices.map(\.key)
                    guard known.contains(voice.lowercased()) else {
                        throw SayError(description: "No Kitten voice named \(voice). Voices: \(known.joined(separator: ", "))")
                    }
                }
                var samples: [Float] = [], starts: [Double] = []
                for chunk in chunks {
                    var part: [Float] = []
                    if name.hasPrefix("kitten/") {
                        try kitten!.model.say(chunk.text, voice: voice, misaki: kitten!.misaki) { part += $0 }
                    } else {
                        if phonon == nil {
                            do {
                                phonon = try await Phonon.load(models: PhononModels.defaultDirectory, language: .english)
                            } catch {
                                throw SayError(description: "Phonon isn't installed at \(PhononModels.defaultDirectory.path), so \(name) can't be recorded: \(error)")
                            }
                        }
                        try await phonon!.setVoice(voice)
                        for try await piece in phonon!.stream(chunk.text) { part += piece }
                    }
                    let offset = Double(samples.count) / 24_000
                    starts += wordStarts(text: chunk.text, samples: part, sampleRate: 24_000).map { offset + $0 }
                    samples += part
                }
                timing.voices[voice] = starts.map { ($0 * 1000).rounded() / 1000 }
                try writePreview(samples, to: dir.appending(path: "\(voice).m4a"))
                print("\(voice): \(String(format: "%.1f", Double(samples.count) / 24_000)) s")
            }
            let encoder = JSONEncoder()
            encoder.outputFormatting = .sortedKeys
            try encoder.encode(timing).write(to: dir.appending(path: "timing.json"))
        }
    case "synth":
        guard args.count == 4 || args.count == 5 else { usage("synth") }
        let dir = URL(filePath: args[3])
        let text = try String(contentsOf: URL(filePath: args[2]), encoding: .utf8)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        // Phonon by default; "kitten" or "kitten/<voice>" speaks with Kitten as Berang installs it.
        let kittenVoice = args.count == 5 && args[4].hasPrefix("kitten") ? args[4].split(separator: "/").dropFirst().first.map(String.init) ?? "eleanor" : nil
        var kitten: (model: Kitten2, misaki: MisakiTextProcessor)?
        var phonon: Phonon?
        if kittenVoice != nil {
            let misaki = MisakiTextProcessor(cache: Kitten2.lexicons(in: Kitten2.defaultFolder))
            try await misaki.prepare()
            kitten = (try Kitten2.load(folder: Kitten2.defaultFolder), misaki)
        } else {
            phonon = try await Phonon.load(models: PhononModels.defaultDirectory, language: .english)
            // The app keeps the voice loaded, so the first utterance's setup is not part of a reading.
            _ = try await phonon!.synthesize("This sentence warms the voice up.")
        }
        var entries: [Entry] = [], firstWords: [Double] = []
        for (p, paragraph) in text.components(separatedBy: "\n\n").enumerated() where !paragraph.isEmpty {
            let clock = ContinuousClock.now
            for (c, chunk) in prepare(text: paragraph, urls: .domain).enumerated() {
                var samples: [Float] = [], firstAudio: Duration?
                if let kitten, let kittenVoice {
                    try kitten.model.say(chunk.text, voice: kittenVoice, misaki: kitten.misaki) { samples += $0 }
                } else if let phonon {
                    for try await part in phonon.stream(chunk.text) {
                        firstAudio = firstAudio ?? ContinuousClock.now - clock
                        samples += part
                    }
                }
                if c == 0, let firstAudio, let start = wordStarts(text: chunk.text, samples: samples, sampleRate: 24_000).first {
                    firstWords.append(firstAudio / .seconds(1) + start)
                }
                let name = "p\(p)c\(c).wav"
                try writeWAV(samples, to: dir.appending(path: name))
                entries.append(Entry(wav: name, text: chunk.text))
            }
        }
        try JSONEncoder().encode(entries).write(to: dir.appending(path: "manifest.json"))
        try JSONEncoder().encode(firstWords).write(to: dir.appending(path: "first-word.json"))
        print("\(entries.count) chunks")
    case "estimate":
        guard args.count == 3 else { usage("estimate") }
        let dir = URL(filePath: args[2])
        let entries = try JSONDecoder().decode([Entry].self, from: Data(contentsOf: dir.appending(path: "manifest.json")))
        let clock = ContinuousClock.now
        let estimates = try entries.map { e in
            let samples = try readWAV(dir.appending(path: e.wav))
            return Estimate(wav: e.wav, words: e.text.split(whereSeparator: \.isWhitespace).map(String.init),
                            starts: wordStarts(text: e.text, samples: samples, sampleRate: 24_000), seconds: Double(samples.count) / 24_000)
        }
        let took = ContinuousClock.now - clock
        try JSONEncoder().encode(estimates).write(to: dir.appending(path: "estimates.json"))
        print("\(estimates.count) chunks in \(Int(took / .milliseconds(1))) ms")
    default:
        usage("")
    }
} catch {
    FileHandle.standardError.write(Data("\(error)\n".utf8))
    exit(1)
}
