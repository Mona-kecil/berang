import Testing
@testable import Heteronyms

/// A sentence and the word it should mark with a sound, or nothing when Misaki should choose.
struct Case: CustomTestStringConvertible {
    let text: String
    let word: String
    let sound: String?
    var testDescription: String { text }

    init(_ text: String, _ word: String, _ sound: String?) { (self.text, self.word, self.sound) = (text, word, sound) }

    /// The sentence with `word` marked, which is how `mark` should return it.
    var marked: String {
        guard let sound, let found = text.firstMatch(of: try! Regex("\\b\(word)\\b")) else { return text }
        var marked = text
        marked.replaceSubrange(found.range, with: "[\(word)](/\(sound)/)")
        return marked
    }
}

private let noun = "lˈIvz", verb = "lˈɪvz", adjective = "lˈIv", infinitive = "lˈɪv", past = "ɹˈɛd", letter = "ˈA"

@Test(arguments: [
    // lives, the noun
    Case("A cat has nine lives.", "lives", noun),
    Case("Doctors save lives every day.", "lives", noun),
    Case("Everyone's lives changed after the move.", "lives", noun),
    Case("Their daily lives in the city are quiet.", "lives", noun),
    Case("Ordinary people's lives are getting harder.", "lives", noun),
    Case("The kids' lives were quiet.", "lives", noun),
    Case("Hundreds died, ruined lives.", "lives", noun),
    // lives, the verb
    Case("That's where the work lives, and it helps.", "lives", verb),
    Case("The code lives in a separate repository.", "lives", verb),
    Case("Her whole family lives in Bandung.", "lives", verb),
    Case("Nobody knows where the old server lives.", "lives", verb),
    Case("Who lives in that house?", "lives", verb),
    // lives, left to Misaki
    Case("Their work lives and home lives blur together.", "lives", nil),
    Case("Lives were lost in the flood.", "lives", nil),
    Case("Rewrite the [lives](/lˈIvz/) in this line.", "lives", nil),
])
func lives(_ c: Case) { #expect(Heteronyms.mark(c.text) == c.marked) }

@Test(arguments: [
    Case("A live wire hung from the pole.", "live", adjective),
    Case("The show is broadcast live.", "live", adjective),
    Case("The band will play live tonight.", "live", adjective),
    Case("The concert goes live at nine.", "live", adjective),
    Case("I want to live somewhere warm.", "live", infinitive),
    Case("They live on the third floor.", "live", infinitive),
    Case("Many people live in the city.", "live", infinitive),
    Case("Where do your files live?", "live", infinitive),
    Case("People who live alone need company.", "live", infinitive),
    // the clause ends, but "live" is an adverb here
    Case("Millions watched the match live.", "live", nil),
    Case("Live updates appear on the front page.", "live", nil),
    Case("Some live concerts sell out.", "live", nil),
    Case("Set up a live-stream.", "live", nil),
])
func live(_ c: Case) { #expect(Heteronyms.mark(c.text) == c.marked) }

@Test(arguments: [
    Case("Have you read the docs?", "read", past),
    Case("She has already read all of his books.", "read", past),
    Case("I've read it twice.", "read", past),
    Case("The letter was read aloud.", "read", past),
    Case("Yesterday I read the first chapter.", "read", past),
    Case("I read that book last year.", "read", past),
    Case("She read the whole thing two days ago.", "read", past),
    Case("I read every night before bed.", "read", nil),
    Case("Read the docs first.", "read", nil),
    Case("Did you read it yesterday?", "read", nil),
    Case("Yesterday we decided to read the manual.", "read", nil),
    Case("Books are read more often in winter.", "read", nil),
    Case("You can read it on your phone.", "read", nil),
    Case("I will read it tomorrow.", "read", nil),
])
func read(_ c: Case) { #expect(Heteronyms.mark(c.text) == c.marked) }

@Test(arguments: [
    Case("He seemed content with the answer.", "content", "kəntˈɛnt"),
    Case("She stayed content after dinner.", "content", "kəntˈɛnt"),
    Case("I'm content with that.", "content", "kəntˈɛnt"),
    Case("The page loads its content slowly.", "content", nil),
    Case("We publish new content every week.", "content", nil),
    Case("They became content creators.", "content", nil),
    Case("The page feels content-heavy.", "content", nil),
    Case("The difference is minute.", "minute", "mInˈut"),
    Case("These differences are very minute compared to the rest.", "minute", "mInˈut"),
    Case("Wait a minute before trying again.", "minute", nil),
    Case("Every minute counts.", "minute", nil),
    Case("He wound the rope around the post.", "wound", "wˈWnd"),
    Case("The road had wound through the hills.", "wound", "wˈWnd"),
    Case("The wound healed in a week.", "wound", nil),
    Case("A deep wound needs care.", "wound", nil),
])
func others(_ c: Case) { #expect(Heteronyms.mark(c.text) == c.marked) }

@Test(arguments: [
    Case("A I is changing how we work.", "A", letter),
    Case("A T and T raised its prices.", "A", letter),
    Case("Shares of A T and T fell.", "A", letter),
    Case("The U S A won the match.", "A", letter),
    Case("He plays for the L A Lakers.", "A", letter),
    Case("Q and A sessions run every Friday.", "A", letter),
    Case("Vitamin A helps your eyes.", "A", letter),
    Case("Plan A failed, so we tried plan B.", "A", letter),
    Case("He said A is for apple.", "A", letter),
    Case("I got an A on the test.", "A", letter),
    Case("A dog barked at the mailman.", "A", nil),
    Case("A T-shirt is cheaper than a jacket.", "A", nil),
    Case("A U S citizen can vote.", "A", nil),
    Case("Note: A good plan beats luck.", "A", nil),
    Case("WHAT A DAY it was.", "A", nil),
    Case("He told Man Bites A Dog.", "A", nil),
    Case("She is a doctor.", "A", nil),
])
func letters(_ c: Case) { #expect(Heteronyms.mark(c.text) == c.marked) }

@Test func spellsOnlyTheLetterInAQAndA() {
    #expect(Heteronyms.mark("A Q and A session was held.") == "A Q and [A](/ˈA/) session was held.")
}

@Test func keepsPunctuationAndSpacing() {
    #expect(Heteronyms.mark("Where it lives, \"and\" more.\n\nNext") == "Where it [lives](/lˈɪvz/), \"and\" more.\n\nNext")
    #expect(Heteronyms.mark("") == "")
    #expect(Heteronyms.mark("No heteronyms here — just 3 numbers.") == "No heteronyms here — just 3 numbers.")
}
