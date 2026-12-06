import AppKit
import ApplicationServices
import BerangCore

/// A window's accessibility tree, in the core's words.
final class AXSource: PageSource, @unchecked Sendable {
    private var elements: [AXUIElement] = []
    private var nodes: [UInt32: NodeInfo] = [:]
    private var named: [CFHashCode: [UInt32]] = [:]

    /// Names `element` for the core. An element has one name, so the focused element is its node in the tree.
    func id(of element: AXUIElement) -> UInt32 {
        let hash = CFHash(element)
        if let known = named[hash]?.first(where: { CFEqual(elements[Int($0)], element) }) { return known }
        elements.append(element)
        let id = UInt32(elements.count - 1)
        named[hash, default: []].append(id)
        return id
    }

    func element(_ id: UInt32) -> AXUIElement { elements[Int(id)] }

    func node(id: UInt32) -> NodeInfo {
        if let info = nodes[id] { return info }
        let v = element(id).get([kAXRoleAttribute, kAXSubroleAttribute, kAXValueAttribute, kAXChildrenAttribute])
        let children = (v[3] as? [AXUIElement] ?? []).map(self.id(of:))
        let info = NodeInfo(role: Self.role(v[0] as? String), purpose: Self.purpose(v[1] as? String),
                            value: v[2] as? String, children: children)
        nodes[id] = info
        return info
    }

    func details(id: UInt32) -> Details {
        let v = element(id).get([kAXRoleDescriptionAttribute, "AXDOMClassList"])
        return Details(isFigure: Self.figureNames.contains(v[0] as? String ?? ""), classes: v[1] as? [String] ?? [])
    }

    /// The text a browser renders for the node, read through WebKit/Chromium text markers.
    func rendered(id: UInt32) -> String? {
        let element = element(id)
        // Chromium exposes the range as a plain attribute, WebKit as a parameterized one.
        guard let range = element.get("AXTextMarkerRangeForUIElement")
            ?? element.get("AXTextMarkerRangeForUIElement", element) else { return nil }
        return element.get("AXStringForTextMarkerRange", range) as? String
    }

    func columnHeaders(id: UInt32) -> UInt32 {
        UInt32(((element(id).get("AXColumnHeaderUIElements") as? [AXUIElement]) ?? []).count)
    }

    func url(id: UInt32) -> String? {
        (element(id).get("AXURL") as? URL)?.absoluteString
    }

    static func role(_ ax: String?) -> Role { ax.flatMap { roles[$0] } ?? .other }

    static func purpose(_ ax: String?) -> Purpose { ax.flatMap { purposes[$0] } ?? .none }

    private static let roles: [String: Role] = {
        var roles: [String: Role] = [
            "AXWindow": .window, "AXWebArea": .document, "AXPage": .page, "AXGroup": .group, "AXStaticText": .text,
            "AXHeading": .heading, "AXList": .list, "AXListMarker": .listMarker, "AXTable": .table, "AXTextArea": .textArea,
            "AXImage": .image,
        ]
        for control in ["AXButton", "AXPopUpButton", "AXMenuButton", "AXTextField", "AXCheckBox", "AXRadioButton", "AXComboBox",
                        "AXMenu", "AXMenuBar", "AXToolbar", "AXScrollBar", "AXSlider", "AXTabGroup"] {
            roles[control] = .control
        }
        return roles
    }()

    private static let purposes: [String: Purpose] = [
        "AXLandmarkMain": .main, "AXLandmarkNavigation": .navigation, "AXLandmarkBanner": .banner,
        "AXLandmarkContentInfo": .contentInfo, "AXLandmarkSearch": .search, "AXLandmarkForm": .form,
        "AXLandmarkComplementary": .complementary, "AXLandmarkRegion": .region, "AXApplicationDialog": .dialog,
        "AXApplicationAlertDialog": .dialog, "AXDocumentNote": .note, "AXDocumentArticle": .article,
        "AXPreformattedStyleGroup": .preformatted, "AXCodeStyleGroup": .code, "AXSharedDocumentContainer": .pdfPages,
        "AXPDFPluginSubrole": .pdfPages,
    ]

    /// What browsers call a figure. The name is localized; WebKit's comes from WebCore's strings.
    private static let figureNames: Set = {
        let webCore = Bundle(path: "/System/Library/Frameworks/WebKit.framework/Frameworks/WebCore.framework")
        return ["figure", webCore?.localizedString(forKey: "figure", value: nil, table: nil) ?? "figure"]
    }()
}

extension AXUIElement {
    func get(_ attribute: String) -> AnyObject? {
        var v: AnyObject?
        return AXUIElementCopyAttributeValue(self, attribute as CFString, &v) == .success ? v : nil
    }

    func get(_ attribute: String, _ parameter: AnyObject) -> AnyObject? {
        var v: AnyObject?
        return AXUIElementCopyParameterizedAttributeValue(self, attribute as CFString, parameter, &v) == .success ? v : nil
    }

    /// Several attributes in one call. A missing one comes back as an error value, which no cast matches.
    func get(_ attributes: [String]) -> [AnyObject?] {
        var out: CFArray?
        AXUIElementCopyMultipleAttributeValues(self, attributes as CFArray, [], &out)
        let v = (out as? [AnyObject]) ?? []
        return attributes.indices.map { $0 < v.count ? v[$0] : nil }
    }

    func string(_ attribute: String) -> String? { get(attribute) as? String }

    func element(_ attribute: String) -> AXUIElement? {
        guard let v = get(attribute), CFGetTypeID(v) == AXUIElementGetTypeID() else { return nil }
        return (v as! AXUIElement)
    }

    var pid: pid_t {
        var p: pid_t = 0
        AXUIElementGetPid(self, &p)
        return p
    }
}
