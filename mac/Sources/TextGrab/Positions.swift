import BerangCore
import Foundation

/// The paragraph each page was last read at, kept in the settings so a return to the page can continue from it.
public final class Positions {
    private let defaults: UserDefaults
    private let key = "positions"
    private let core: ReadingPositions

    public init(defaults: UserDefaults = .standard, limit: Int = 200) {
        self.defaults = defaults
        core = ReadingPositions(stored: defaults.data(forKey: key), limit: UInt32(limit))
    }

    /// The saved block of `page` in `blocks`, if the page has a saved position.
    public func resume(_ page: String, in blocks: [Block]) -> Int? {
        core.resume(page: page, blocks: blocks.map(\.text)).map(Int.init)
    }

    public func remember(_ page: String, _ block: Block, at index: Int) {
        core.remember(page: page, index: UInt32(index), text: block.text)
        defaults.set(core.stored(), forKey: key)
    }

    public func forget(_ page: String) {
        core.forget(page: page)
        defaults.set(core.stored(), forKey: key)
    }
}
