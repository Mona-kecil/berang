// Mac test helper for the GPUI spike. Built and driven by tools/mac-test.sh; each command prints
// one fact. Needs Accessibility access for the terminal that runs it.
//
//   front                      the frontmost app
//   windows <owner>            on-screen windows of an app: id, layer, x, y, w, h
//   tree <pid> [depth]         accessibility tree (role, title, description)
//   click <x> <y>              a left click at a screen point
//   type <char>                one key press, refused unless TextEdit is frontmost
//   extras <pid>               the app's menu bar extra (the tray icon) and its frame
//   press <pid> [<title>]      open the tray menu, or press one of its items
//   keywin <pid>               whether the app has a key or main window
import AppKit
import ApplicationServices

func attr(_ e: AXUIElement, _ a: String) -> AnyObject? {
    var v: CFTypeRef?
    return AXUIElementCopyAttributeValue(e, a as CFString, &v) == .success ? (v as AnyObject?) : nil
}

func dump(_ e: AXUIElement, _ depth: Int, _ max: Int) {
    let role = attr(e, "AXRole") as? String ?? "?"
    let title = attr(e, "AXTitle") as? String ?? ""
    let desc = attr(e, "AXDescription") as? String ?? ""
    print(String(repeating: "  ", count: depth) + "\(role) title=\"\(title)\" desc=\"\(desc)\"")
    guard depth < max, let kids = attr(e, "AXChildren") as? [AXUIElement] else { return }
    for k in kids { dump(k, depth + 1, max) }
}

let a = CommandLine.arguments
guard a.count > 1 else { print("usage: probe <command>"); exit(64) }
switch a[1] {
case "front":
    let f = NSWorkspace.shared.frontmostApplication
    print("frontmost: \(f?.localizedName ?? "nil")")
case "windows":
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    for w in list where (w[kCGWindowOwnerName as String] as? String ?? "").contains(a[2]) {
        let b = w[kCGWindowBounds as String] as! [String: Double]
        print("id=\(w[kCGWindowNumber as String]!) layer=\(w[kCGWindowLayer as String]!) x=\(Int(b["X"]!)) y=\(Int(b["Y"]!)) w=\(Int(b["Width"]!)) h=\(Int(b["Height"]!))")
    }
case "tree":
    dump(AXUIElementCreateApplication(pid_t(a[2])!), 0, Int(a.count > 3 ? a[3] : "12")!)
case "click":
    let pt = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
    for t in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: pt, mouseButton: .left)!.post(tap: .cghidEventTap)
        usleep(80_000)
    }
    print("clicked \(Int(pt.x)) \(Int(pt.y))")
case "type":
    guard NSWorkspace.shared.frontmostApplication?.bundleIdentifier == "com.apple.TextEdit" else {
        print("refused: TextEdit is not frontmost"); exit(2)
    }
    let ch = Array(a[2].utf16)
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)!
        e.keyboardSetUnicodeString(stringLength: ch.count, unicodeString: ch)
        e.post(tap: .cghidEventTap)
        usleep(60_000)
    }
    print("typed \(a[2])")
case "extras":
    let app = AXUIElementCreateApplication(pid_t(a[2])!)
    guard let bar = attr(app, "AXExtrasMenuBar") as! AXUIElement?,
          let item = (attr(bar, "AXChildren") as? [AXUIElement])?.first else { print("no tray item"); exit(1) }
    print("tray item at \(attr(item, "AXPosition") ?? "?" as AnyObject) size \(attr(item, "AXSize") ?? "?" as AnyObject)")
case "press":
    let app = AXUIElementCreateApplication(pid_t(a[2])!)
    let bar = attr(app, "AXExtrasMenuBar") as! AXUIElement
    let item = (attr(bar, "AXChildren") as! [AXUIElement])[0]
    if a.count > 3 {
        let menu = (attr(item, "AXChildren") as? [AXUIElement])?.first
        let entries = menu.flatMap { attr($0, "AXChildren") as? [AXUIElement] } ?? []
        for en in entries where (attr(en, "AXTitle") as? String) == a[3] {
            print("pressed \(a[3]): \(AXUIElementPerformAction(en, "AXPress" as CFString).rawValue)"); exit(0)
        }
        print("no item \(a[3])"); exit(1)
    }
    // Opening the menu blocks until it closes, so the caller runs this in the background.
    _ = AXUIElementPerformAction(item, "AXPress" as CFString)
case "keywin":
    let app = AXUIElementCreateApplication(pid_t(a[2])!)
    for n in ["AXFocusedWindow", "AXMainWindow"] { print("\(n): \(attr(app, n) == nil ? "none" : "set")") }
default:
    print("unknown command \(a[1])"); exit(64)
}
