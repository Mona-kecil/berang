import BerangCore
import Testing
@testable import TextGrab

@Test(arguments: [
    ("AXStaticText", Role.text), ("AXHeading", .heading), ("AXWebArea", .document), ("AXButton", .control),
    ("AXToolbar", .control), ("AXTextField", .control), ("AXTextArea", .textArea), ("AXLink", .other),
])
func mapsAccessibilityRoles(_ ax: String, _ role: Role) {
    #expect(AXSource.role(ax) == role)
}

@Test(arguments: [
    ("AXLandmarkMain", Purpose.main), ("AXDocumentArticle", .article), ("AXApplicationAlertDialog", .dialog),
    ("AXPDFPluginSubrole", .pdfPages), ("AXSharedDocumentContainer", .pdfPages), ("AXSearchField", .none),
])
func mapsAccessibilitySubroles(_ ax: String, _ purpose: Purpose) {
    #expect(AXSource.purpose(ax) == purpose)
}

@Test func missingRolesAreOther() {
    #expect(AXSource.role(nil) == .other)
    #expect(AXSource.purpose(nil) == .none)
}
