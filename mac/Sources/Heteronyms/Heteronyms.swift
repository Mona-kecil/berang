import Foundation

/// Words whose sound depends on the sentence, as Kitten should say them.
///
/// Misaki picks a heteronym's sound from Apple's part-of-speech tagger, which takes "lives" in "the work lives" for
/// a noun, "lives" in "save lives" for a verb, and never reports the past tense that tells "read" (red) from
/// "read" (reed). It also says the capital "A" in "A T and T" as the article. Misaki takes `[word](/phonemes/)` as a
/// sound its caller has chosen, so `mark` writes that around the words a rule is sure of and leaves every other
/// word to Misaki. A rule that is unsure leaves the word alone.
public enum Heteronyms {
    /// `text` with an override around each word the rules are sure of.
    public static func mark(_ text: String) -> String {
        let words = Word.split(text)
        var marked = "", copied = text.startIndex
        for i in words.indices {
            let word = words[i], context = Context(words: words, i: i)
            guard !context.joined, !text.isLinked(word.range), let sound = Sound.of(context) else { continue }
            marked += text[copied ..< word.range.lowerBound] + "[\(word.text)](/\(sound)/)"
            copied = word.range.upperBound
        }
        return marked + text[copied...]
    }
}

// MARK: - Words

/// What lies between a word and the next.
private enum Gap {
    case space, comma, hyphen, apostrophe
    /// Anything that ends a sentence or a clause, and the end of the text.
    case stop

    init(_ between: Substring, atEnd: Bool) {
        let marks = between.trimmingCharacters(in: .whitespaces)
        if between.contains("\n") { self = .stop }
        else if marks.isEmpty { self = atEnd ? .stop : .space }
        else if marks == "," { self = .comma }
        else if between == "-" { self = .hyphen }
        else if marks == "'" || marks == "’" { self = .apostrophe }
        else { self = .stop }
    }
}

private struct Word {
    let range: Range<String.Index>
    let text: String
    let lower: String
    let after: Gap

    var isCapitalLetter: Bool { text.count == 1 && text.first!.isUppercase }
    var isAllCaps: Bool { text.count > 1 && text.allSatisfy(\.isUppercase) }
    var isCapitalized: Bool { text.count > 1 && text.first!.isUppercase && !isAllCaps }

    static func split(_ text: String) -> [Word] {
        let found = text.matches(of: /[A-Za-z]+(?:['’][A-Za-z]+)*/)
        return found.indices.map { i in
            let match = found[i]
            let end = i + 1 < found.count ? found[i + 1].range.lowerBound : text.endIndex
            let said = String(match.output)
            return Word(
                range: match.range, text: said, lower: said.lowercased().replacing("’", with: "'"),
                after: Gap(text[match.range.upperBound ..< end], atEnd: i + 1 == found.count))
        }
    }
}

private extension String {
    /// Whether `range` sits in Misaki's own `[word](phonemes)` markup.
    func isLinked(_ range: Range<String.Index>) -> Bool {
        (range.lowerBound > startIndex && self[index(before: range.lowerBound)] == "[")
            || (range.upperBound < endIndex && self[range.upperBound] == "]")
    }

    var isAdverb: Bool { adverbs.contains(self) || (count > 4 && hasSuffix("ly") && !notAdverbs.contains(self)) }
}

/// One word and the words around it.
private struct Context {
    let words: [Word]
    let i: Int

    var word: Word { words[i] }
    /// The next word, when nothing but a space comes between.
    var next: Word? { word.after == .space && i + 1 < words.count ? words[i + 1] : nil }
    var nextLower: String { next?.lower ?? "" }
    var clauseEnd: Bool { word.after == .comma || word.after == .stop }
    /// A hyphen joins the word to another, and Berang says a joined word as two words in a row.
    var joined: Bool { word.after == .hyphen || (i > 0 && words[i - 1].after == .hyphen) }
    var startsSentence: Bool { i == 0 || words[i - 1].after == .stop }

    /// Up to `n` words before this one in the same clause, nearest first.
    func before(_ n: Int) -> [Word] {
        var found: [Word] = [], j = i
        while j > 0, words[j - 1].after == .space, found.count < n { j -= 1; found.append(words[j]) }
        return found
    }

    /// Up to `n` words before this one with the adverbs next to it left out, nearest first, and whether there were any.
    func beforeAdverbs(_ n: Int) -> (words: [String], skipped: Bool) {
        var found: [String] = [], skipped = false
        for w in before(n + 4) where found.count < n {
            if found.isEmpty, w.lower.isAdverb { skipped = true } else { found.append(w.lower) }
        }
        return (found, skipped)
    }

    /// Whether the sentence names a time in the past: "yesterday", "ago", "last week".
    func sentenceHasPastTime() -> Bool {
        var start = i, end = i
        while start > 0, words[start - 1].after != .stop { start -= 1 }
        while end + 1 < words.count, words[end].after != .stop { end += 1 }
        return (start ... end).contains { j in
            pastTimes.contains(words[j].lower) || (words[j].lower == "last" && j < end && times.contains(words[j + 1].lower))
        }
    }
}

// MARK: - Rules

private enum Sound {
    static func of(_ c: Context) -> String? {
        if c.word.text == "A" { return letterA(c) }
        switch c.word.lower {
        case "lives": return lives(c)
        case "live": return live(c)
        case "read": return read(c)
        case "content": return content(c)
        case "minute": return minute(c)
        case "wound": return wound(c)
        default: return nil
        }
    }

    /// "lives": the plural of life after a determiner, an adjective, a possessive, or a verb that takes lives; the
    /// verb after a pronoun, or after a noun when the clause ends or a place follows.
    private static func lives(_ c: Context) -> String? {
        if c.i > 0, c.words[c.i - 1].after == .apostrophe { return "lˈIvz" }
        guard let p = c.before(1).first?.lower else { return nil }
        if p.hasSuffix("'s") || livesNounLeads.contains(p) { return "lˈIvz" }
        if p.hasSuffix("ed") || p.hasSuffix("ing") { return nil }
        if subjects.contains(p) { return "lˈɪvz" }
        return nounSubject(c, endCounts: true) ? "lˈɪvz" : nil
    }

    /// "live": the verb after "to", a modal, "do", or a subject pronoun, and after a noun the way "lives" is; the
    /// adjective after an article or possessive, and after "go", "play", "broadcast", or "be".
    private static func live(_ c: Context) -> String? {
        guard let p = c.before(1).first?.lower else { return nil }
        if liveVerbLeads.contains(p) || p.hasSuffix("'ll") || p.hasSuffix("'d") { return "lˈɪv" }
        if liveAdjectiveLeads.contains(p) { return "lˈIv" }
        let asked = c.before(5).contains { ["do", "does", "did"].contains($0.lower) }
        return nounSubject(c, endCounts: asked) ? "lˈɪv" : nil
    }

    /// Whether the word after a noun is its verb: a determiner, a possessive, or "where" starts the noun phrase, and
    /// a preposition or place follows, or the clause ends and `endCounts`. "the match live" ends its clause as an
    /// adverb does, so only a question asked with "do" counts there: "Where do your files live?"
    private static func nounSubject(_ c: Context, endCounts: Bool) -> Bool {
        guard c.before(3).contains(where: { nounPhraseStarts.contains($0.lower) }) else { return false }
        return places.contains(c.nextLower) || (c.clauseEnd && endCounts)
    }

    /// "read": past after "have", "has", "had", "was", "were", or "been", also across a subject as in "Have you
    /// read"; and after a subject pronoun when the sentence names a time in the past. Present otherwise, which is
    /// Misaki's own choice.
    private static func read(_ c: Context) -> String? {
        let lead = c.beforeAdverbs(2).words
        guard let p = lead.first else { return nil }
        if pastAuxiliaries.contains(p) || p.hasSuffix("'ve") { return "ɹˈɛd" }
        guard pronounSubjects.contains(p) else { return nil }
        if lead.count > 1, pastAuxiliaries.contains(lead[1]) { return "ɹˈɛd" }
        let blocked = c.before(5).contains { blockers.contains($0.lower) }
        return !blocked && c.sentenceHasPastTime() ? "ɹˈɛd" : nil
    }

    /// "content", unlike its noun, after a verb that links it to its subject and before "with", "to", and the like.
    private static func content(_ c: Context) -> String? {
        let (lead, skipped) = c.beforeAdverbs(1)
        guard let p = lead.first else { return nil }
        let tail = c.clauseEnd || contentTails.contains(c.nextLower)
        if linking.contains(p) { return tail ? "kəntˈɛnt" : nil }
        if copulas.contains(p) || p.hasSuffix("'m") || p.hasSuffix("'re") {
            return contentPrepositions.contains(c.nextLower) || (skipped && tail) ? "kəntˈɛnt" : nil
        }
        return nil
    }

    /// "minute", tiny, only when a verb that links it to its subject comes before it and the clause ends.
    private static func minute(_ c: Context) -> String? {
        guard let p = c.beforeAdverbs(1).words.first, copulas.contains(p) || linking.contains(p) else { return nil }
        return c.clauseEnd || ["in", "compared", "relative", "when"].contains(c.nextLower) ? "mInˈut" : nil
    }

    /// "wound", the past of wind, after "he", "she", or "it", and after "have" or "be", where the verb that hurts
    /// is "wounded".
    private static func wound(_ c: Context) -> String? {
        guard let p = c.beforeAdverbs(1).words.first else { return nil }
        return ["he", "she", "it"].contains(p) || pastAuxiliaries.contains(p) || p.hasSuffix("'ve") ? "wˈWnd" : nil
    }

    /// "A" as a letter. After another capital letter, as in "U S A" or "L A Lakers". At the start of a sentence, where
    /// an article is capitalised too, only when the spelled word is plainly one: "A I", or "A T and T" but not "A Q
    /// and A" from "A Q&A". Anywhere else in a sentence, since an article is capitalised only to start a sentence or
    /// a title: "Vitamin A helps" and "Q and A", but not "WHAT A DAY" or "Man Bites A Dog".
    private static func letterA(_ c: Context) -> String? {
        let letter = "ˈA"
        if c.i > 0, c.words[c.i - 1].after == .space, c.words[c.i - 1].isCapitalLetter, c.words[c.i - 1].text != "I" { return letter }
        if c.startsSentence {
            guard let next = c.next, next.isCapitalLetter, next.after != .hyphen else { return nil }
            if next.text == "I" { return letter }
            let run = c.words[(c.i + 1)...].prefix(3)
            guard run.count == 3, run.map(\.after).prefix(2).allSatisfy({ $0 == .space }) else { return nil }
            let (and, last) = (run[run.startIndex + 1], run[run.startIndex + 2])
            return and.lower == "and" && last.isCapitalLetter && last.text != "A" && last.after != .hyphen ? letter : nil
        }
        let before = c.words[c.i - 1]
        if before.isAllCaps { return nil }
        if let next = c.next, next.isAllCaps || next.isCapitalized { return nil }
        return letter
    }
}

// MARK: - Word lists

private func list(_ words: String) -> Set<String> { Set(words.split(separator: " ").map(String.init)) }

private let articles = list("the a an this these those")
private let possessives = list("my your his her its our their whose")
private let quantifiers = list(
    "some any no every each all both many most few several more other another such countless numerous one two three four "
        + "five six seven eight nine ten eleven twelve dozen dozens hundred hundreds thousand thousands million millions")
/// Words that start a noun phrase, so the word after a noun inside one is a verb.
private let nounPhraseStarts = articles.union(possessives).union(quantifiers).union(list("that where"))

private let livesAdjectives = list(
    "daily everyday ordinary private personal whole entire own real public professional working digital past previous future "
        + "early later young old new little human innocent normal busy separate happy healthy long short better social other "
        + "full good hard easy quiet simple comfortable meaningful different same regular modern fulfilling second double")
private let livesVerbs = list(
    "save saves saved saving risk risks risked risking lose loses lost losing claim claims claimed ruin ruins ruined threaten "
        + "threatens threatened change changes changed changing improve improves improved transform transforms transformed "
        + "touch touches touched shape shapes shaped spend spends spent give gives gave giving sacrifice sacrificed end ends "
        + "ended take takes took taking enrich enriched protect protects protected endanger endangers endangered rebuild "
        + "rebuilt build builds built of")
private let livesNounLeads = articles.subtracting(["that"]).union(possessives).union(quantifiers).union(livesAdjectives).union(livesVerbs)
private let subjects = list("he she it who which that everyone everybody someone somebody anyone anybody nobody everything something nothing")
private let places = list(
    "in on at near with inside outside within under beside behind between among around across through here there alone nearby "
        + "abroad together next off by from upstairs downstairs somewhere elsewhere overseas")

private let liveVerbLeads = list(
    "to we they you i who do does did don't doesn't didn't can could will would shall should must may might cannot can't won't "
        + "wouldn't couldn't not let's please")
private let liveAdjectiveLeads = list(
    "a an the this its their our my your his her "
        + "go goes went going gone play plays played playing broadcast broadcasts broadcasted stream streams streamed streaming "
        + "perform performs performed performing air airs aired airing watch watched watching is are was were be been being")

private let pastAuxiliaries = list("have has had haven't hasn't hadn't was were wasn't weren't been")
private let pronounSubjects = list("i you we they he she it who anyone anybody everyone everybody someone somebody nobody")
private let blockers = list("to will would can could should must may might shall do does did don't doesn't didn't won't can't cannot let's please if whenever unless")
private let pastTimes = list("yesterday ago earlier already")
private let times = list(
    "night week month year summer winter spring autumn fall weekend century decade time semester quarter monday tuesday "
        + "wednesday thursday friday saturday sunday january february march april may june july august september october november december")

private let adverbs = list(
    "already just never ever not also still only finally previously recently once yet really actually always all both "
        + "very quite perfectly entirely rather more less pretty so too fairly reasonably completely now simply extremely relatively then")
private let notAdverbs = list("family reply supply apply assembly italy belly jelly rally ally")

private let linking = list("seem seems seemed feel feels felt look looks looked remain remains remained stay stays stayed become becomes became")
private let copulas = list("be is are was were been am being")
private let contentPrepositions = list("with to that in about enough being")
private let contentTails = contentPrepositions.union(list("when after until because now here there again today tonight"))
