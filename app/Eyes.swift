import AppKit
import ApplicationServices

/// Text found on the screen. Places count from the top left of the main screen.
struct Found {
    /// A paragraph, and where it is.
    struct Block {
        var letters: NSRange, isHead = false
        /// Where all of it and some of its letters are right now, if the other app says.
        var frame: () -> CGRect? = { nil }
        var spot: (NSRange) -> CGRect? = { _ in nil }
    }

    var text: String
    var blocks: [Block] = []
    var app: pid_t = 0
    /// The user pointed at this letter instead of selecting.
    var at: Int?
    /// Whether this is all there is, or `page` can find more.
    var isWhole = false
    var page: () -> Found? = { nil }
    /// The part of the window that shows the text; the rest is scrolled away.
    var view: () -> CGRect? = { nil }
    var isPicture = false

    init(_ text: String, app: pid_t = 0, isHead: Bool = false, frame: @escaping () -> CGRect? = { nil }, spot: @escaping (NSRange) -> CGRect? = { _ in nil }) {
        (self.text, self.app) = (text, app)
        blocks = [Block(letters: NSRange(location: 0, length: text.utf16.count), isHead: isHead, frame: frame, spot: spot)]
    }

    static func join(_ parts: [Found]) -> Found? {
        guard var all = parts.first else { return nil }
        for part in parts.dropFirst() {
            all.text += "\n\n"
            let start = all.text.utf16.count
            all.text += part.text
            all.blocks += part.blocks.map { block in
                var block = block
                block.letters.location += start
                return block
            }
        }
        return all
    }

    /// The request that reads this.
    func request(_ size: String) -> [String: Any] {
        var out: [String: Any] = ["text": text, "whole": isWhole, "heads": blocks.filter(\.isHead).map(\.letters.location)]
        if let at { (out["at"], out["size"]) = (at, size) }
        return out
    }

    func block(of letter: Int) -> Int? { blocks.lastIndex { $0.letters.location <= letter } }

    func spot(_ range: NSRange) -> CGRect? {
        guard let i = block(of: range.location), NSMaxRange(range) <= NSMaxRange(blocks[i].letters) else { return nil }
        return blocks[i].spot(NSRange(location: range.location - blocks[i].letters.location, length: range.length))
    }

    private func words(in range: NSRange) -> [NSRange] {
        let letters = text as NSString, space = CharacterSet.whitespacesAndNewlines
        var out: [NSRange] = [], place = range.location
        while place < NSMaxRange(range) {
            let gap = letters.rangeOfCharacter(from: space, range: NSRange(location: place, length: NSMaxRange(range) - place))
            let end = gap.length == 0 ? NSMaxRange(range) : gap.location
            if end > place { out.append(NSRange(location: place, length: end - place)) }
            place = end + max(1, gap.length)
        }
        return out
    }

    /// The word of a block at a place on the screen, found in a few questions.
    func letter(at point: CGPoint, in block: Int) -> Int {
        let words = words(in: blocks[block].letters)
        var (low, high) = (0, words.count)
        while low + 1 < high {
            let middle = (low + high) / 2
            guard let box = spot(words[middle]) else { break }
            let later = point.y > box.maxY || point.y > box.minY && point.x >= box.minX
            if later { low = middle } else { high = middle }
        }
        return words.isEmpty ? blocks[block].letters.location : words[low].location
    }

    /// Where a piece of the text is, around one of its letters: whole
    /// paragraphs as one box, parts of one line by line.
    func boxes(of piece: NSRange, around letter: Int) -> [CGRect] {
        guard let middle = block(of: letter) else { return [] }
        let view = view() ?? .infinite
        var out: [CGRect] = []
        func add(_ i: Int) -> Bool {
            let letters = blocks[i].letters, part = NSIntersectionRange(piece, letters)
            guard part.length > 0 else { return false }
            if part.length == letters.length {
                guard let box = blocks[i].frame()?.intersection(view), !box.isEmpty else { return false }
                out.append(box)
                return true
            }
            for box in words(in: part).prefix(200).compactMap(spot) where view.intersects(box) {
                if let last = out.last, abs(last.midY - box.midY) < box.height / 2 { out[out.count - 1] = last.union(box) } else { out.append(box) }
            }
            return true
        }
        for i in middle..<blocks.count where !add(i) { break }
        for i in stride(from: middle - 1, through: 0, by: -1) where !add(i) { break }
        return out
    }
}

/// Reads other apps' windows through the accessibility interface. It can be
/// slow when another app is slow, so it never runs on the main thread.
enum Eyes {
    static let queue = DispatchQueue(label: "eyes", qos: .userInitiated)
    static var allowed: Bool { AXIsProcessTrusted() }

    static func ask() {
        AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary)
        openSettings("Privacy_Accessibility")
    }

    static func openSettings(_ pane: String) {
        guard !App.unseen, let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") else { return }
        NSWorkspace.shared.open(url)
    }

    // MARK: Asking other apps

    private static func raw(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
    }

    private static func ask(_ element: AXUIElement, _ name: String, _ about: CFTypeRef) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyParameterizedAttributeValue(element, name as CFString, about, &value) == .success ? value : nil
    }

    private static func text(_ element: AXUIElement, _ name: String) -> String? { raw(element, name) as? String }

    private static func element(_ value: CFTypeRef?) -> AXUIElement? {
        guard let value, CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return unsafeDowncast(value, to: AXUIElement.self)
    }

    private static func rect(_ value: CFTypeRef?) -> CGRect? {
        var rect = CGRect.zero
        guard let value, CFGetTypeID(value) == AXValueGetTypeID(), AXValueGetValue(unsafeDowncast(value, to: AXValue.self), .cgRect, &rect), rect.width > 0 else { return nil }
        return rect
    }

    private static func range(_ value: CFTypeRef?) -> NSRange? {
        var range = CFRange()
        guard let value, CFGetTypeID(value) == AXValueGetTypeID(), AXValueGetValue(unsafeDowncast(value, to: AXValue.self), .cfRange, &range) else { return nil }
        return NSRange(location: range.location, length: range.length)
    }

    private static func bounds(_ element: AXUIElement, _ range: NSRange) -> CGRect? {
        var range = CFRange(location: range.location, length: range.length)
        return AXValueCreate(.cfRange, &range).flatMap { rect(ask(element, "AXBoundsForRange", $0)) }
    }

    /// The same for web pages, which number their letters with markers. The
    /// letters found must be the letters asked for; otherwise there is no place.
    private static func bounds(_ page: AXUIElement, from start: CFTypeRef, _ range: NSRange, expecting word: String) -> CGRect? {
        guard let first = ask(page, "AXIndexForTextMarker", start) as? Int,
              let from = ask(page, "AXTextMarkerForIndex", (first + range.location) as CFNumber),
              let to = ask(page, "AXTextMarkerForIndex", (first + range.location + range.length) as CFNumber),
              let span = ask(page, "AXTextMarkerRangeForUnorderedTextMarkers", [from, to] as CFArray),
              ask(page, "AXStringForTextMarkerRange", span) as? String == word else { return nil }
        return rect(ask(page, "AXBoundsForTextMarkerRange", span))
    }

    private struct Node {
        var role = "", detail = "", value: CFTypeRef?, children: [AXUIElement] = [], frame = CGRect.null
        var isText: Bool { role == "AXStaticText" }
        /// Part of a line of text rather than a block of its own.
        var isInline: Bool { isText || role == "AXLink" || detail.hasSuffix("StyleGroup") }
        var isEditor: Bool { role == "AXTextArea" || role == "AXTextField" || role == "AXComboBox" }
        var isSecret: Bool { detail == "AXSecureTextField" }
    }

    private static func look(_ element: AXUIElement) -> Node {
        let names = ["AXRole", "AXSubrole", "AXValue", "AXChildren", "AXFrame"]
        var values: CFArray?
        guard AXUIElementCopyMultipleAttributeValues(element, names as CFArray, [], &values) == .success, let all = values as [AnyObject]?, all.count == 5 else { return Node() }
        return Node(role: all[0] as? String ?? "", detail: all[1] as? String ?? "", value: all[2],
                    children: (all[3] as? [AnyObject])?.compactMap { Self.element($0) } ?? [], frame: rect(all[4]) ?? .null)
    }

    // MARK: The selection

    static func selection(in app: pid_t) throws -> Found? {
        if app == getpid() { return onMain { ownSelection() } }
        guard allowed else { throw Refusal.text }
        let root = AXUIElementCreateApplication(app)
        var focus = element(raw(root, "AXFocusedUIElement"))
        if focus == nil {
            // Apps built on Chromium stay silent until they are asked to speak.
            AXUIElementSetAttributeValue(root, "AXManualAccessibility" as CFString, kCFBooleanTrue)
            for _ in 0..<12 where focus == nil {
                usleep(25_000)
                focus = element(raw(root, "AXFocusedUIElement"))
            }
        }
        // Some web pages have a selection without saying that they have the focus.
        guard let focus = focus ?? window(of: root).flatMap(webPage) else { return nil }
        if look(focus).isSecret { throw Refusal.password }

        var next: AXUIElement? = focus
        for _ in 0..<12 {
            guard let page = next else { break }
            if let marked = raw(page, "AXSelectedTextMarkerRange"), let text = ask(page, "AXStringForTextMarkerRange", marked) as? String, !text.blank {
                let start = ask(page, "AXStartTextMarkerForTextMarkerRange", marked) ?? marked
                let letters = text as NSString, frame = { rect(ask(page, "AXBoundsForTextMarkerRange", marked)) }
                var found = Found(text, app: app, frame: frame) { bounds(page, from: start, $0, expecting: letters.substring(with: $0)) }
                found.view = view(around: page)
                found.page = { Self.page(in: app, around: frame()) }
                return found
            }
            if let text = text(page, "AXSelectedText"), !text.blank {
                guard let chosen = range(raw(page, "AXSelectedTextRange")) else { return Found(text, app: app) }
                let frame = { bounds(page, chosen) }
                var found = Found(text, app: app, frame: frame) { bounds(page, NSRange(location: chosen.location + $0.location, length: $0.length)) }
                found.view = view(around: page)
                found.page = {
                    let node = look(page)
                    return node.isEditor ? editor(page, node, app, at: chosen.location) : Self.page(in: app, around: frame())
                }
                return found
            }
            next = element(raw(page, "AXParent"))
        }
        return nil
    }

    /// The practice sentence of the first launch: what is selected of it, or all.
    private static func ownSelection() -> Found? {
        guard let view = Windows.shared.practice else { return nil }
        let all = NSRange(location: 0, length: view.string.utf16.count), chosen = view.selectedRange().length > 0 ? view.selectedRange() : all
        let spot = { [weak view] (range: NSRange) in
            onMain {
                guard let view, view.window != nil else { return CGRect?.none }
                return flip(view.firstRect(forCharacterRange: NSRange(location: chosen.location + range.location, length: range.length), actualRange: nil))
            }
        }
        var found = Found((view.string as NSString).substring(with: chosen), app: getpid(), spot: spot)
        (found.isWhole, found.at) = (true, chosen == all ? 0 : nil)
        return found
    }

    /// Between places that count from the top and places that count from the bottom.
    static func flip(_ rect: CGRect) -> CGRect {
        CGRect(x: rect.minX, y: (NSScreen.screens.first?.frame.height ?? 0) - rect.maxY, width: rect.width, height: rect.height)
    }

    // MARK: Blocks of text

    private static func hit(_ point: CGPoint, _ only: pid_t? = nil) -> (AXUIElement, pid_t)? {
        var hit: AXUIElement?, app: pid_t = 0
        let root = only.map(AXUIElementCreateApplication) ?? AXUIElementCreateSystemWide()
        AXUIElementCopyElementAtPosition(root, Float(point.x), Float(point.y), &hit)
        guard let hit = hit ?? only.flatMap({ _ in window(of: root) }) else { return nil }
        AXUIElementGetPid(hit, &app)
        return (hit, app)
    }

    static func isShowing(_ app: pid_t, at point: CGPoint) -> Bool { App.unseen || hit(point)?.1 == app }

    /// The paragraph at a place on the screen, of one app or of the one in front there.
    static func block(at point: CGPoint, in only: pid_t? = nil, exactly: Bool) throws -> Found? {
        guard allowed else { throw Refusal.text }
        guard let (first, app) = hit(point, only) else { return nil }
        var hit = first, node = look(first)
        // Some apps answer with a whole pane; its text is further in.
        for _ in 0..<40 where !node.isInline && !node.isEditor {
            guard let inner = node.children.prefix(100).lazy.map({ ($0, look($0)) }).last(where: { $0.1.frame.contains(point) }) else { break }
            (hit, node) = inner
        }
        if node.isSecret { throw Refusal.password }
        if node.isEditor {
            var spot = point
            return editor(hit, node, app, at: AXValueCreate(.cgPoint, &spot).flatMap { range(ask(hit, "AXRangeForPosition", $0)) }?.location ?? 0)
        }
        // Climb out of links and bold words to the block that holds the line.
        var block = hit, inside = node
        for _ in 0..<6 where inside.isInline {
            guard let parent = element(raw(block, "AXParent")) else { break }
            (block, inside) = (parent, look(parent))
        }
        var walk = Walk(app: app, limit: 400)
        walk.go(block, inside)
        guard var found = walk.found.first(where: { $0.blocks[0].frame()?.insetBy(dx: -4, dy: -4).contains(point) == true }) else { return nil }
        found.at = exactly ? found.letter(at: point, in: 0) : 0
        found.view = view(around: block)
        let frame = found.blocks[0].frame
        found.page = { page(in: app, around: frame()) }
        return found
    }

    /// All text of an editor, with its lines as they are.
    private static func editor(_ element: AXUIElement, _ node: Node, _ app: pid_t, at: Int) -> Found? {
        guard let text = node.value as? NSString, !(text as String).blank else { return nil }
        var found = Found(text as String, app: app)
        (found.at, found.isWhole, found.blocks, found.view) = (at, true, [], view(around: element))
        text.enumerateSubstrings(in: NSRange(location: 0, length: text.length), options: [.byParagraphs, .substringNotRequired]) { _, place, _, stop in
            guard place.length > 0 else { return }
            found.blocks.append(Found.Block(letters: place, frame: { bounds(element, place) }) { bounds(element, NSRange(location: place.location + $0.location, length: $0.length)) })
            stop.pointee = ObjCBool(found.blocks.count >= 20_000)
        }
        return found
    }

    /// The nearest part of a window that scrolls, or that holds a web page.
    private static func view(around element: AXUIElement) -> () -> CGRect? {
        var next: AXUIElement? = element, web: AXUIElement?
        for _ in 0..<40 {
            guard let here = next, let role = text(here, "AXRole"), role != "AXWindow" else { break }
            if role == "AXScrollArea" { return { rect(raw(here, "AXFrame")) } }
            if role == "AXWebArea" { web = here }
            next = Self.element(raw(here, "AXParent"))
        }
        return { web.flatMap { rect(raw($0, "AXFrame")) } }
    }

    private struct Walk {
        let app: pid_t
        var limit: Int
        var found: [Found] = []
        private var isHead = false
        private let ends = CFAbsoluteTimeGetCurrent() + 1.5
        private static let skipped: Set = ["AXMenuBar", "AXToolbar", "AXButton", "AXScrollBar", "AXPopUpButton", "AXMenuButton", "AXCheckBox", "AXRadioButton", "AXSlider", "AXSplitter", "AXMenu"]

        init(app: pid_t, limit: Int) { (self.app, self.limit) = (app, limit) }

        mutating func go(_ element: AXUIElement, _ node: Node, _ depth: Int = 0) {
            guard limit > 0, depth < 60, CFAbsoluteTimeGetCurrent() < ends else { return }
            if node.isText { return flush([(element, node)]) }
            if node.isEditor {
                if node.role == "AXTextArea", let text = editor(element, node, app, at: 0) { found.append(text) }
                return
            }
            isHead = node.role == "AXHeading"
            var line: [(AXUIElement, Node)] = []
            for child in node.children {
                limit -= 1
                let inner = look(child)
                if inner.isInline {
                    for word in words(child, inner) {
                        // Labels below each other are not one paragraph; a line that wraps overlaps.
                        if let last = line.last?.1.frame, word.1.frame.minY > last.maxY - 3 || word.1.frame.minX > last.maxX + 40 { flush(line); line = [] }
                        line.append(word)
                    }
                } else if !Self.skipped.contains(inner.role) {
                    flush(line)
                    line = []
                    go(child, inner, depth + 1)
                    isHead = false
                }
            }
            flush(line)
        }

        private mutating func words(_ element: AXUIElement, _ node: Node, _ depth: Int = 0) -> [(AXUIElement, Node)] {
            if node.isText { return [(element, node)] }
            guard depth < 4 else { return [] }
            return node.children.flatMap { child -> [(AXUIElement, Node)] in
                limit -= 1
                return words(child, look(child), depth + 1)
            }
        }

        private mutating func flush(_ line: [(AXUIElement, Node)]) {
            var parts: [(start: Int, length: Int, element: AXUIElement)] = [], text = ""
            for (element, node) in line {
                guard let words = node.value as? String else { continue }
                parts.append((text.utf16.count, words.utf16.count, element))
                text += words
            }
            guard !text.blank else { return }
            let frame = { () -> CGRect? in
                let all = parts.compactMap { rect(raw($0.element, "AXFrame")) }.reduce(CGRect.null) { $0.union($1) }
                return all.isNull ? nil : all
            }
            found.append(Found(text, app: app, isHead: isHead, frame: frame) { range in
                guard let part = parts.last(where: { $0.start <= range.location }), NSMaxRange(range) <= part.start + part.length else { return nil }
                return letters(part.element, NSRange(location: range.location - part.start, length: range.length))
            })
        }
    }

    /// Letters inside one piece of text, by number or by marker.
    private static func letters(_ element: AXUIElement, _ range: NSRange) -> CGRect? {
        if let rect = bounds(element, range) { return rect }
        guard let all = ask(element, "AXTextMarkerRangeForUIElement", element), let start = ask(element, "AXStartTextMarkerForTextMarkerRange", all),
              let text = text(element, "AXValue") as NSString?, NSMaxRange(range) <= text.length else { return nil }
        return bounds(element, from: start, range, expecting: text.substring(with: range))
    }

    /// All the text in the front window of an app, in reading order. `at` is
    /// where the text begins that is inside `frame` now.
    static func page(in app: pid_t, around frame: CGRect? = nil) -> Found? {
        let root = AXUIElementCreateApplication(app)
        guard let window = window(of: root) else { return nil }
        let page = webPage(in: window) ?? window
        var walk = Walk(app: app, limit: 5000)
        walk.go(page, look(page))
        guard var found = Found.join(walk.found) else { return nil }
        let first = frame.flatMap { frame in found.blocks.first { $0.frame()?.intersects(frame) == true } }
        (found.isWhole, found.at, found.view) = (true, first?.letters.location, view(around: page))
        return found
    }

    private static func window(of app: AXUIElement) -> AXUIElement? {
        element(raw(app, "AXFocusedWindow")) ?? element((raw(app, "AXWindows") as? [AnyObject])?.first)
    }

    private static func webPage(in window: AXUIElement) -> AXUIElement? {
        var row = [window]
        for _ in 0..<14 {
            var next: [AXUIElement] = []
            for element in row.prefix(60) {
                let node = look(element)
                if node.role == "AXWebArea" { return element }
                next += node.children.prefix(40)
            }
            row = next
        }
        return nil
    }
}

extension String {
    var blank: Bool { allSatisfy(\.isWhitespace) }
}
