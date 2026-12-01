import Foundation
import Testing
@testable import TextGrab

/// A MediaWiki site that wraps the article in a div whose only class is mw-parser-output, as some wikis do, is read.
/// On Wikipedia that wrapper alone holds a page indicator, such as the coordinates, which is skipped.
@Test func readsAnArticleWrappedInParserOutputAlone() throws {
    let json = #"""
    {"r": "AXWindow", "c": [{"r": "AXWebArea", "c": [{"r": "AXGroup", "s": "AXLandmarkMain", "c": [
        {"r": "AXGroup", "k": ["mw-parser-output"], "c": [
            {"r": "AXStaticText", "v": "Coordinates: 6°11′S 106°50′E"}
        ]},
        {"r": "AXGroup", "k": ["mw-parser-output"], "c": [
            {"r": "AXHeading", "c": [{"r": "AXStaticText", "v": "History"}]},
            {"r": "AXGroup", "c": [{"r": "AXStaticText", "v": "The town grew around its harbour."}]}
        ]}
    ]}]}]}
    """#
    let blocks = read(saved: try JSONDecoder().decode(SavedNode.self, from: Data(json.utf8)))
    #expect(blocks.map(\.text) == ["History", "The town grew around its harbour."])
}
