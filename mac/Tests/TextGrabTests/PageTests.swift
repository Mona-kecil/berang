import Foundation

struct SavedPage: Sendable {
    static let folder = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Pages")
}
