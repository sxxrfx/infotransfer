import AppKit
import ApplicationServices

/// Text found on the screen. Places count from the top left of the main screen.
struct Found {
    var text: String
    var frame = CGRect.null
    var app: pid_t = 0
    /// Where some of the letters are right now, if the other app says.
    var spot: (NSRange) -> CGRect? = { _ in nil }

    static func join(_ parts: [Found]) -> Found? {
        guard let first = parts.first else { return nil }
        guard parts.count > 1 else { return first }
        var starts: [Int] = [], text = ""
        for part in parts {
            if !text.isEmpty { text += "\n\n" }
            starts.append(text.utf16.count)
            text += part.text
        }
        return Found(text: text, frame: parts.reduce(.null) { $0.union($1.frame) }, app: first.app) { range in
            guard let i = starts.lastIndex(where: { $0 <= range.location }) else { return nil }
            return parts[i].spot(NSRange(location: range.location - starts[i], length: range.length))
        }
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
        guard let focus else { return nil }
        if look(focus).isSecret { throw Refusal.password }

        var next: AXUIElement? = focus
        for _ in 0..<12 {
            guard let page = next else { break }
            if let marked = raw(page, "AXSelectedTextMarkerRange"), let text = ask(page, "AXStringForTextMarkerRange", marked) as? String, !text.blank {
                let start = ask(page, "AXStartTextMarkerForTextMarkerRange", marked) ?? marked
                let letters = text as NSString
                return Found(text: text, frame: rect(ask(page, "AXBoundsForTextMarkerRange", marked)) ?? .null, app: app) {
                    bounds(page, from: start, $0, expecting: letters.substring(with: $0))
                }
            }
            if let text = text(page, "AXSelectedText"), !text.blank {
                guard let chosen = range(raw(page, "AXSelectedTextRange")) else { return Found(text: text, app: app) }
                return Found(text: text, frame: bounds(page, chosen) ?? .null, app: app) {
                    bounds(page, NSRange(location: chosen.location + $0.location, length: $0.length))
                }
            }
            next = element(raw(page, "AXParent"))
        }
        return nil
    }

    private static func ownSelection() -> Found? {
        guard let view = Windows.shared.practice, view.selectedRange().length > 0 else { return nil }
        let chosen = view.selectedRange()
        return Found(text: (view.string as NSString).substring(with: chosen), app: getpid()) { [weak view] range in
            onMain {
                guard let view, view.window != nil else { return nil }
                return flip(view.firstRect(forCharacterRange: NSRange(location: chosen.location + range.location, length: range.length), actualRange: nil))
            }
        }
    }

    /// Between places that count from the top and places that count from the bottom.
    static func flip(_ rect: CGRect) -> CGRect {
        CGRect(x: rect.minX, y: (NSScreen.screens.first?.frame.height ?? 0) - rect.maxY, width: rect.width, height: rect.height)
    }

    // MARK: Blocks of text

    private static func appAt(_ point: CGPoint) -> (AXUIElement, pid_t)? {
        var hit: AXUIElement?, app: pid_t = 0
        guard AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &hit) == .success, let hit else { return nil }
        AXUIElementGetPid(hit, &app)
        return (hit, app)
    }

    static func isShowing(_ app: pid_t, at point: CGPoint) -> Bool { appAt(point)?.1 == app }

    /// The paragraph at a place on the screen, and all that follows it when asked.
    static func block(at point: CGPoint, andOn: Bool) throws -> Found? {
        guard allowed else { throw Refusal.text }
        guard let (hit, app) = appAt(point) else { return nil }
        let node = look(hit)
        if node.isSecret { throw Refusal.password }
        var found: Found?
        if node.isEditor {
            var spot = point
            let letter = AXValueCreate(.cgPoint, &spot).flatMap { range(ask(hit, "AXRangeForPosition", $0)) }?.location ?? 0
            let parts = paragraphs(hit, node, app)
            guard let i = parts.lastIndex(where: { $0.start <= letter }) else { return nil }
            return Found.join(parts[i...(andOn ? parts.count - 1 : i)].map(\.found))
        }
        // Climb out of links and bold words to the block that holds the line.
        var block = hit, inside = node
        for _ in 0..<6 where inside.isInline {
            guard let parent = element(raw(block, "AXParent")) else { break }
            (block, inside) = (parent, look(parent))
        }
        var walk = Walk(app: app, limit: 400)
        walk.go(block, inside)
        found = walk.found.first { $0.frame.insetBy(dx: -4, dy: -4).contains(point) }
        guard andOn, let start = found else { return found }
        let all = sections(in: app)
        guard let i = all.firstIndex(where: { $0.text == start.text && $0.frame.intersects(start.frame) }) else { return found }
        return Found.join(Array(all[i...]))
    }

    private static func paragraphs(_ element: AXUIElement, _ node: Node, _ app: pid_t) -> [(start: Int, found: Found)] {
        guard let text = node.value as? NSString else { return [] }
        var out: [(Int, Found)] = []
        text.enumerateSubstrings(in: NSRange(location: 0, length: text.length), options: .byParagraphs) { part, place, _, stop in
            guard let part, !part.blank else { return }
            out.append((place.location, Found(text: part, frame: .null, app: app) { bounds(element, NSRange(location: place.location + $0.location, length: $0.length)) }))
            if out.count >= 4000 { stop.pointee = true }
        }
        return out
    }

    private struct Walk {
        let app: pid_t
        var limit: Int
        var found: [Found] = []
        private let ends = CFAbsoluteTimeGetCurrent() + 1.5
        private static let skipped: Set = ["AXMenuBar", "AXToolbar", "AXButton", "AXScrollBar", "AXPopUpButton", "AXMenuButton", "AXCheckBox", "AXRadioButton", "AXSlider", "AXSplitter", "AXMenu"]

        init(app: pid_t, limit: Int) { (self.app, self.limit) = (app, limit) }

        mutating func go(_ element: AXUIElement, _ node: Node, _ depth: Int = 0) {
            guard limit > 0, depth < 60, CFAbsoluteTimeGetCurrent() < ends else { return }
            if node.isText { return flush([(element, node)]) }
            if node.isEditor {
                found += node.isSecret || node.role != "AXTextArea" ? [] : paragraphs(element, node, app).map(\.found)
                return
            }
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
            var parts: [(start: Int, length: Int, element: AXUIElement)] = [], text = "", frame = CGRect.null
            for (element, node) in line {
                guard let words = node.value as? String else { continue }
                parts.append((text.utf16.count, words.utf16.count, element))
                text += words
                frame = frame.union(node.frame)
            }
            guard !text.blank else { return }
            found.append(Found(text: text, frame: frame, app: app) { range in
                guard let part = parts.last(where: { $0.start <= range.location }), range.location + range.length <= part.start + part.length else { return nil }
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

    /// Every block in the front window of an app, in reading order.
    static func sections(in app: pid_t) -> [Found] {
        let root = AXUIElementCreateApplication(app)
        guard let window = element(raw(root, "AXFocusedWindow")) ?? element((raw(root, "AXWindows") as? [AnyObject])?.first) else { return [] }
        let page = webPage(in: window) ?? window
        var walk = Walk(app: app, limit: 5000)
        walk.go(page, look(page))
        return walk.found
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

    static func windowFrame(of app: pid_t) -> CGRect? {
        element(raw(AXUIElementCreateApplication(app), "AXFocusedWindow")).flatMap { rect(raw($0, "AXFrame")) }
    }

    /// At most nine sections that can be seen now, each with a number key.
    static func numbered(in app: pid_t, andOn: Bool) throws -> [Found] {
        guard allowed else { throw Refusal.text }
        guard let window = windowFrame(of: app) else { return [] }
        let all = sections(in: app).map { part -> Found in
            guard part.frame.isNull else { return part }
            // Editors only know where the letters on the screen are.
            var part = part
            let length = part.text.utf16.count
            part.frame = [0, length - 1].compactMap { part.spot(NSRange(location: $0, length: 1)) }.reduce(.null) { $0.union($1) }
            return part
        }
        func seen(_ part: Found) -> Bool { !part.frame.isNull && window.insetBy(dx: 0, dy: 8).contains(CGPoint(x: part.frame.midX, y: max(part.frame.minY, min(part.frame.midY, window.maxY - 20)))) }
        guard let first = all.firstIndex(where: seen), let last = all.lastIndex(where: seen) else { return [] }
        var groups = all[first...last].filter(seen).map { [$0] }
        // Short neighbours belong together: a heading with its text, items of a list.
        while groups.count > 9 {
            let sizes = groups.map { $0.reduce(0) { $0 + $1.text.count } }
            let i = (0..<groups.count - 1).min { sizes[$0] + sizes[$0 + 1] < sizes[$1] + sizes[$1 + 1] } ?? 0
            groups[i] += groups.remove(at: i + 1)
        }
        let parts = groups.compactMap(Found.join)
        guard andOn else { return parts }
        // Carrying on: each number reads from there to the end of the page.
        let rest = Array(all[(last + 1)...])
        return parts.indices.compactMap { i in
            var whole = Found.join(Array(parts[i...]) + rest)
            whole?.frame = parts[i].frame
            return whole
        }
    }
}

extension String {
    var blank: Bool { allSatisfy(\.isWhitespace) }
}
