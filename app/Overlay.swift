import AppKit

/// A window that floats above everything and never takes the keyboard.
class Floating: NSPanel {
    init() {
        super.init(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        (isOpaque, hasShadow, ignoresMouseEvents, hidesOnDeactivate, isReleasedWhenClosed) = (false, false, true, false, false)
        backgroundColor = .clear
        level = .statusBar
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        if App.unseen { alphaValue = 0 }
    }

    override var canBecomeKey: Bool { false }
}

/// The line at the bottom of the screen: the words being read, or a notice.
final class Caption: Flipped {
    enum Showing: Equatable {
        case nothing
        case words(line: [String], now: Int, note: String)
        case notice(String, button: String?)
    }

    static let shared = Caption(frame: .zero)
    private lazy var panel: Floating = {
        let panel = Floating()
        panel.hasShadow = true
        panel.contentView = self
        return panel
    }()
    private(set) var showing = Showing.nothing
    private static let size: CGFloat = 20

    var text: String? {
        switch showing {
        case .nothing: nil
        case .words(let line, _, _): line.joined(separator: " ")
        case .notice(let notice, _): notice
        }
    }

    func show(_ new: Showing, act: @escaping () -> Void = {}) {
        guard new != showing else { return }
        showing = new
        subviews.forEach { $0.removeFromSuperview() }
        var width: CGFloat = 44, height: CGFloat = 52
        switch new {
        case .nothing: return panel.orderOut(nil)
        case .words(let line, _, let note):
            width += line.joined(separator: " ").width(Self.size) + (note.isEmpty ? 0 : 18 + note.width(15))
        case .notice(let notice, let button):
            width += notice.width(Self.size)
            if let button {
                let view = Button(button, .second, act: act)
                put(view, width - 4, 10, view.room, 38)
                (width, height) = (width + view.room + 8, 58)
            }
            NSAccessibility.post(element: NSApp as Any, notification: .announcementRequested, userInfo: [.announcement: notice, .priority: NSAccessibilityPriorityLevel.high.rawValue])
        }
        panel.ignoresMouseEvents = subviews.isEmpty || App.unseen
        let mouse = NSEvent.mouseLocation
        let screen = (NSScreen.screens.first { $0.frame.contains(mouse) } ?? NSScreen.screens[0]).visibleFrame
        width = min(width, screen.width - 40)
        panel.setFrame(CGRect(x: (screen.midX - width / 2).rounded(), y: screen.minY + 72, width: width, height: height), display: true)
        needsDisplay = true
        panel.orderFrontRegardless()
    }

    override func draw(_ dirty: NSRect) {
        bounds.fill(Sakura.back, round: 16)
        bounds.outline(Sakura.edge, round: 16)
        var x: CGFloat = 22
        func word(_ text: String, _ size: CGFloat, _ color: NSColor, lit: Bool = false) {
            let width = text.width(size)
            let box = CGRect(x: x, y: 0, width: width, height: bounds.height)
            if lit { box.insetBy(dx: -5, dy: 11).fill(Sakura.glow, round: 5) }
            text.draw(in: box, size, .regular, color)
            x += width
        }
        switch showing {
        case .nothing: break
        case .words(let line, let now, let note):
            let space = " ".width(Self.size)
            for (i, text) in line.enumerated() {
                word(text, Self.size, i < now ? Sakura.soft : Sakura.ink, lit: i == now)
                x += space
            }
            x += 18 - space
            word(note, 15, Sakura.soft)
        case .notice(let notice, _): word(notice, Self.size, Sakura.ink)
        }
    }
}

/// Rings, numbers, the box being drawn and the word being read, on top of other apps.
final class Marks: NSView {
    enum Kind: String { case ring, numbers, box, word }

    static let shared = Marks(frame: .zero)
    private(set) var kind: Kind?
    private lazy var panel: Floating = {
        let panel = Floating()
        panel.contentView = self
        return panel
    }()
    private var origin = CGPoint.zero, places: [CGRect] = []
    private var picked: (Int?) -> Void = { _ in }, drawn: (CGRect?) -> Void = { _ in }
    private var start: CGPoint?

    override var isFlipped: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    private func begin(_ new: Kind, near place: CGRect?) {
        if new != kind { clear() }
        kind = new
        wantsLayer = true
        layer?.isGeometryFlipped = true
        let point = place.map { Eyes.flip($0) }.map { CGPoint(x: $0.midX, y: $0.midY) } ?? NSEvent.mouseLocation
        let screen = NSScreen.screens.first { $0.frame.contains(point) } ?? NSScreen.screens[0]
        origin = Eyes.flip(screen.frame).origin
        panel.setFrame(screen.frame, display: false)
        panel.ignoresMouseEvents = App.unseen || !(new == .numbers || new == .box)
        panel.orderFrontRegardless()
    }

    func clear() {
        guard kind != nil else { return }
        (kind, start, places) = (nil, nil, [])
        layer?.sublayers?.forEach { $0.removeFromSuperlayer() }
        panel.orderOut(nil)
    }

    private func outline(_ rect: CGRect, by gap: CGFloat = 0) -> CALayer {
        let ring = CALayer()
        ring.frame = rect.offsetBy(dx: -origin.x, dy: -origin.y).insetBy(dx: -gap, dy: -gap)
        (ring.cornerRadius, ring.borderWidth) = (8, 2.5)
        effectiveAppearance.performAsCurrentDrawingAppearance { ring.borderColor = Sakura.pink.cgColor }
        return ring
    }

    func ring(_ rect: CGRect) {
        begin(.ring, near: rect)
        layer?.sublayers = [outline(rect, by: 8)]
    }

    func word(_ rect: CGRect) {
        let fresh = kind != .word
        begin(.word, near: rect)
        let layer = self.layer?.sublayers?.first ?? CALayer()
        CATransaction.begin()
        CATransaction.setAnimationDuration(fresh ? 0 : 0.09)
        layer.frame = rect.offsetBy(dx: -origin.x, dy: -origin.y).insetBy(dx: -3, dy: -2)
        layer.cornerRadius = 5
        effectiveAppearance.performAsCurrentDrawingAppearance { layer.backgroundColor = Sakura.pink.withAlphaComponent(0.28).cgColor }
        CATransaction.commit()
        if layer.superlayer == nil { self.layer?.addSublayer(layer) }
    }

    func numbers(_ rects: [CGRect], picked: @escaping (Int?) -> Void) {
        begin(.numbers, near: rects.first)
        (places, self.picked) = (rects, picked)
        layer?.sublayers = rects.enumerated().flatMap { i, rect -> [CALayer] in
            let ring = outline(rect, by: 6), badge = CALayer(), text = CATextLayer()
            ring.borderWidth = 1.5
            badge.frame = CGRect(x: max(4, ring.frame.minX - 16), y: ring.frame.minY - 6, width: 30, height: 30)
            (badge.cornerRadius, badge.borderWidth) = (15, 1.5)
            (text.string, text.fontSize, text.alignmentMode, text.contentsScale) = ("\(i + 1)", 15, .center, panel.backingScaleFactor)
            text.font = NSFont.systemFont(ofSize: 15, weight: .semibold)
            text.frame = CGRect(x: 0, y: 5, width: 30, height: 20)
            effectiveAppearance.performAsCurrentDrawingAppearance {
                (badge.backgroundColor, badge.borderColor, text.foregroundColor) = (Sakura.back.cgColor, Sakura.pink.cgColor, Sakura.ink.cgColor)
            }
            badge.addSublayer(text)
            return [ring, badge]
        }
    }

    func box(drawn: @escaping (CGRect?) -> Void) {
        begin(.box, near: nil)
        self.drawn = drawn
        // Fully clear windows let clicks through.
        let veil = CALayer()
        veil.frame = bounds
        veil.backgroundColor = NSColor.black.withAlphaComponent(0.06).cgColor
        layer?.sublayers = [veil]
    }

    private func place(_ event: NSEvent) -> CGPoint {
        let point = convert(event.locationInWindow, from: nil)
        return CGPoint(x: point.x + origin.x, y: point.y + origin.y)
    }

    override func mouseDown(with event: NSEvent) {
        let point = place(event)
        switch kind {
        case .numbers: picked(places.firstIndex { $0.insetBy(dx: -24, dy: -10).contains(point) })
        case .box: start = point
        default: break
        }
    }

    private func rect(to event: NSEvent) -> CGRect? {
        guard kind == .box, let start else { return nil }
        let end = place(event)
        return CGRect(x: min(start.x, end.x), y: min(start.y, end.y), width: abs(end.x - start.x), height: abs(end.y - start.y))
    }

    override func mouseDragged(with event: NSEvent) {
        guard let rect = rect(to: event), let veil = layer?.sublayers?.first else { return }
        layer?.sublayers = [veil, outline(rect)]
    }

    override func mouseUp(with event: NSEvent) {
        guard let rect = rect(to: event) else { return }
        clear()
        drawn(rect.width > 8 && rect.height > 8 ? rect : nil)
    }

    /// A picture of what is marked, for the command line.
    func picture() -> NSImage {
        NSImage(size: bounds.size, flipped: true) { _ in
            NSGraphicsContext.current.map { self.layer?.render(in: $0.cgContext) }
            return true
        }
    }
}
