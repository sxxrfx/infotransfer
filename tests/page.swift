// A made-up page to read from, in a program of its own. Nobody sees it, but other programs can read it.
//   page text|web|picture|password [select=<paragraph>] [at=<x>,<y>] [focus=no]
//       prints its process number and the corner of its window once it is ready, and ends after five minutes
//   page copy <text> [secret]
//       copies to the clipboard for tests, never to the user's
// With `at` it is visible there: give a place on a display of its own, not on the user's.

import AppKit
import WebKit

let story = [
    "A week of blossom",
    "The first warm week of spring brings the cherry trees into flower, all at once.",
    "The petals last about ten days. A single night of rain can bring them down, which is part of why everyone goes to look.",
    "Older trees flower first.",
]
let words = Array(CommandLine.arguments.dropFirst())
func option(_ name: String) -> String? { words.first { $0.hasPrefix(name + "=") }.map { String($0.dropFirst(name.count + 1)) } }

if words.first == "copy" {
    let board = NSPasteboard(name: .init("app.infotransfer.test"))
    board.clearContents()
    board.setString(words[1], forType: .string)
    if words.last == "secret" { board.setString("", forType: .init("org.nspasteboard.ConcealedType")) }
    exit(0)
}

/// Says it has the keyboard, as the window in front does, without taking the keyboard. A web page names its focus only then.
final class Front: NSWindow {
    override var isKeyWindow: Bool { option("focus") != "no" }
}

/// Says that the page is there, once its words are and its paragraph is selected.
func ready() {
    let corner = window.contentRect(forFrameRect: window.frame)
    print(getpid(), Int(corner.minX), Int(NSScreen.screens[0].frame.height - corner.maxY))
    fflush(stdout)
}

final class Loading: NSObject, WKNavigationDelegate {
    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        view.evaluateJavaScript(chosen.map { "getSelection().selectAllChildren(document.getElementById('p\($0)'))" } ?? "0") { _, _ in ready() }
    }
}

let app = NSApplication.shared, loading = Loading()
app.setActivationPolicy(.accessory)
let size = CGSize(width: 900, height: 640), chosen = option("select").flatMap { Int($0) }
let window = Front(contentRect: CGRect(origin: CGPoint(x: 100, y: 200), size: size), styleMask: words.first == "picture" ? [.borderless] : [.titled], backing: .buffered, defer: false)
// Only a window with a title can have the keyboard focus, and a selection counts only with it.
window.title = "A made-up page"
(window.ignoresMouseEvents, window.alphaValue, window.backgroundColor) = (true, 0, .white)

switch words.first ?? "text" {
case "password":
    let field = NSSecureTextField(frame: CGRect(x: 20, y: 500, width: 300, height: 24))
    field.stringValue = "not a real one"
    window.contentView?.addSubview(field)
    window.makeFirstResponder(field)
case "picture":
    let view = NSImageView(frame: CGRect(origin: .zero, size: size))
    view.image = NSImage(size: size, flipped: true) { all in
        NSColor.white.setFill()
        all.fill()
        for (text, y, height) in [(story[0], 40, 40), (story[1], 120, 20), (story[2], 220, 20), (story[3], 330, 20)] as [(String, CGFloat, CGFloat)] {
            NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: height), .foregroundColor: NSColor.black]).draw(in: CGRect(x: 40, y: y, width: 820, height: 100))
        }
        return true
    }
    // Only the picture has these letters.
    view.setAccessibilityElement(false)
    window.contentView = view
case "web":
    let view = WKWebView(frame: CGRect(origin: .zero, size: size))
    let page = story.enumerated().map { $0 == 0 ? "<h1 id=p0>\($1)</h1>" : "<p id=p\($0)>\($1.replacingOccurrences(of: "warm week", with: "<b>warm week</b>"))</p>" }
    window.contentView = view
    view.navigationDelegate = loading
    view.loadHTMLString("<meta charset=utf-8><body style='font:20px/1.6 Georgia;padding:30px'>\(page.joined())", baseURL: nil)
    window.makeFirstResponder(view)
default:
    let view = NSTextView(frame: CGRect(origin: .zero, size: size)), text = story.joined(separator: "\n\n")
    (view.string, view.font) = (text, .systemFont(ofSize: 20))
    window.contentView = view
    window.makeFirstResponder(view)
    if let chosen { view.setSelectedRange((text as NSString).range(of: story[chosen])) }
}
if let place = option("at")?.split(separator: ",").compactMap({ Double($0) }), place.count == 2 {
    window.alphaValue = 1
    window.setFrameOrigin(CGPoint(x: place[0], y: NSScreen.screens[0].frame.height - place[1] - size.height))
    // The user's pointer is never on the display that this page is on.
    window.ignoresMouseEvents = false
}
window.orderBack(nil)
if words.first != "web" { DispatchQueue.main.async { ready() } }
DispatchQueue.main.asyncAfter(deadline: .now() + 300) { exit(0) }
app.run()
