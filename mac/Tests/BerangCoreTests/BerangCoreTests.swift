import Testing
import BerangCore

@Test func coreReportsItsVersion() {
    #expect(coreVersion().split(separator: ".").count == 3)
}
