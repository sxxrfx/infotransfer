import AppKit

/// A window that floats above everything and never takes the keyboard.
class Floating: NSPanel {
    init(_ view: NSView) {
        super.init(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        (isOpaque, hasShadow, ignoresMouseEvents, hidesOnDeactivate, isReleasedWhenClosed) = (false, false, true, false, false)
        (backgroundColor, colorSpace) = (.clear, .sRGB)
        level = .statusBar
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        if App.unseen { alphaValue = 0 }
        contentView = view
    }

    override var canBecomeKey: Bool { false }

    static func screen(at point: CGPoint) -> NSScreen { NSScreen.screens.first { $0.frame.contains(point) } ?? NSScreen.screens[0] }
}

/// The bar at the bottom of the screen: how much is read, pause and speed, or a notice.
final class Bar: Flipped {
    enum Now { case nothing, reading, paused, resting }

    struct Look: Equatable {
        var isHolding = false, speed = 1.0
        var notice: String?, missing: String?
        var isLooking = false
        var now = Now.nothing
        var sizes: [String] = [], size: String?
        var hasLine = false, isSmall = false
    }

    static let shared = Bar(frame: .zero)
    private lazy var panel: Floating = {
        let panel = Floating(self)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self))
        return panel
    }()
    private(set) var look = Look()
    private(set) var isHovered = false
    private var words = Words(frame: .zero)

    var isShowing: Bool { !subviews.isEmpty }
    /// What it says, for the command line.
    var text: String? { look.notice ?? (look.isLooking ? "Looking at the picture" : look.hasLine ? words.line.joined(separator: " ") : nil) }

    override func mouseEntered(with event: NSEvent) { hover(true) }
    override func mouseExited(with event: NSEvent) { hover(false) }

    private func hover(_ on: Bool) {
        guard on != isHovered else { return }
        isHovered = on
        Core.run("hover", ["on": on])
        Stage.show()
    }

    func line(_ line: [String], now: Int) {
        guard line != words.line || now != words.now else { return }
        (words.line, words.now) = (line, now)
        words.needsDisplay = true
    }

    func show(_ new: Look) {
        guard new != look else { return }
        let old = look
        look = new
        subviews.forEach { $0.removeFromSuperview() }
        var rows: [Row] = []
        if let notice = new.notice {
            var row = Row(height: 46, gap: 14, pad: 14)
            row.add(label(notice, 15, .semibold), notice.width(15, .semibold) + 6, 20)
            if let missing = new.missing {
                let button = Button("Open the list", .second) { Core.run("allow", ["what": missing]) }
                row.add(button, button.room, 34)
            }
            rows = [row]
            if notice != old.notice {
                NSAccessibility.post(element: NSApp as Any, notification: .announcementRequested, userInfo: [.announcement: notice, .priority: NSAccessibilityPriorityLevel.high.rawValue])
            }
        } else if new.isLooking {
            var row = Row(height: 46, gap: 10, pad: 14)
            row.add(Spinner(frame: .zero), 16, 16)
            row.add(label("Looking at the picture", 15, .semibold), "Looking at the picture".width(15, .semibold) + 6, 20)
            rows = [row]
        } else {
            if new.hasLine {
                if !old.hasLine { (words.line, words.now) = ([], 0) }
                var row = Row(height: 46, gap: 0)
                row.add(words, new.isSmall ? 560 : 700, 46)
                rows.append(row)
            }
            if new.now != .nothing { rows.append(controls(new)) }
            if new.isHolding { rows.append(help(new.now != .nothing)) }
        }
        guard !rows.isEmpty else {
            hover(false)
            return panel.orderOut(nil)
        }

        let screen = Floating.screen(at: panel.isVisible ? CGPoint(x: panel.frame.midX, y: panel.frame.midY) : NSEvent.mouseLocation).visibleFrame
        let width = min(screen.width - 40, (rows.map(\.width).max() ?? 0) + 12), height = rows.reduce(12) { $0 + $1.height }
        panel.setFrame(CGRect(x: (screen.midX - width / 2).rounded(), y: screen.minY + 72, width: width, height: height), display: false)
        var y: CGFloat = 6
        for row in rows {
            row.place(in: self, y, width)
            y += row.height
        }
        panel.ignoresMouseEvents = App.unseen || !everything.contains { $0 is Press }
        redraw()
        panel.orderFrontRegardless()
    }

    private func controls(_ look: Look) -> Row {
        var row = Row(height: 40, gap: 2)
        for size in look.sizes where size == look.size || !look.isSmall {
            let chip = Choice(size.capitalized, .chip, isOn: { size == look.size }) { Core.run("size", ["name": size]) }
            row.add(chip, size.capitalized.width(15, .semibold) + 26, 36)
        }
        if look.size == "word", Windows.shared.practice == nil {
            let fix = Button("Say it differently", .link) { Windows.shared.teach(Core.state.oneWord ?? self.words.line.first ?? "") }
            row.add(Flipped(), 11, 1)
            row.add(fix, fix.room + 11, 38)
        }
        if !look.isSmall, !look.sizes.isEmpty { row.add(Rule(), 13, 26) }
        switch look.now {
        case .reading: row.add(Round("Pause", .pause) { Core.run("toggle") }, 38, 38)
        case .paused: row.add(Round("Go on", .play) { Core.run("toggle") }, 38, 38)
        default: row.add(Round("Read it again", .play) { Core.run("again") }, 38, 38)
        }
        if !look.isSmall {
            row.add(Round("Slower", .minus) { Core.run("slower") }, 38, 38)
            let speed = label(speedText(look.speed), 15, .semibold)
            speed.alignment = .center
            row.add(speed, 54, 19)
            row.add(Round("Faster", .plus) { Core.run("faster") }, 38, 38)
        }
        return row
    }

    private func help(_ live: Bool) -> Row {
        var row = Row(height: 30, gap: 6, pad: 12)
        for (key, what) in [("← →", "Less or more"), ("↑ ↓", "Speed"), ("Drag", "Read what is in the box")].suffix(live ? 3 : 1) {
            row.add(label(key, 13, .semibold), key.width(13, .semibold) + 6, 17)
            row.add(label(what, 13, .regular, Paint.soft), what.width(13) + 14, 17)
        }
        return row
    }

    override func draw(_ dirty: NSRect) {
        bounds.fill(Paint.card, round: 20)
        bounds.outline(Paint.rim, round: 20)
    }

    private struct Row {
        let height: CGFloat, gap: CGFloat
        private(set) var width: CGFloat
        private var views: [(NSView, CGFloat, CGFloat)] = []

        /// `pad` is room at both ends; a row of buttons brings its own.
        init(height: CGFloat, gap: CGFloat, pad: CGFloat = 0) { (self.height, self.gap, width) = (height, gap, pad * 2) }

        mutating func add(_ view: NSView, _ wide: CGFloat, _ tall: CGFloat) {
            width += wide + (views.isEmpty ? 0 : gap)
            views.append((view, wide, tall))
        }

        func place(in bar: Flipped, _ y: CGFloat, _ whole: CGFloat) {
            var x = ((whole - views.reduce(CGFloat(views.count - 1) * gap) { $0 + $1.1 }) / 2).rounded()
            for (view, wide, tall) in views {
                bar.put(view, x, y + (height - tall) / 2, wide, tall)
                x += wide + gap
            }
        }
    }

    /// A line of the text, for when the words cannot be marked where they are.
    private final class Words: Flipped {
        var line: [String] = [], now = 0

        override func draw(_ dirty: NSRect) {
            let space: CGFloat = 10
            func widths(_ size: CGFloat) -> [CGFloat] { line.map { $0.width(size, .semibold) } }
            func whole(_ size: CGFloat) -> CGFloat { widths(size).reduce(space * CGFloat(max(0, line.count - 1)), +) }
            let size = stride(from: 21, to: 13, by: -1).first { whole($0) <= bounds.width - 24 } ?? 13
            var x = max(12, (bounds.width - whole(size)) / 2)
            for (i, (text, wide)) in zip(line, widths(size)).enumerated() {
                let box = CGRect(x: x, y: 0, width: wide, height: bounds.height)
                if i == now { box.insetBy(dx: -5, dy: 8).fill(Paint.accent, round: 7) }
                text.draw(in: box, size, .semibold, i == now ? Paint.accentInk : i < now ? Paint.soft : Paint.ink)
                x += wide + space
            }
        }
    }

    private final class Rule: Flipped {
        override func draw(_ dirty: NSRect) { CGRect(x: 6, y: 0, width: 1, height: bounds.height).fill(Paint.line) }
    }

    private final class Spinner: Flipped {
        override func viewDidMoveToWindow() { spin() }
        override func viewDidChangeEffectiveAppearance() { spin() }

        private func spin() {
            wantsLayer = true
            let ring = CAShapeLayer()
            ring.frame = CGRect(x: 0, y: 0, width: 16, height: 16)
            ring.path = CGPath(ellipseIn: ring.bounds.insetBy(dx: 1.5, dy: 1.5), transform: nil)
            (ring.fillColor, ring.lineWidth, ring.strokeEnd) = (nil, 2.5, 0.7)
            effectiveAppearance.performAsCurrentDrawingAppearance { ring.strokeColor = Paint.accent.cgColor }
            layer?.sublayers = [ring]
            guard window != nil, !Motion.isOff else { return }
            let turn = CABasicAnimation(keyPath: "transform.rotation")
            (turn.toValue, turn.duration, turn.repeatCount) = (CGFloat.pi * 2, 0.7, .infinity)
            ring.add(turn, forKey: nil)
        }
    }
}

/// The word being read and the piece it belongs to, marked on top of the other app.
final class Marks: NSView {
    static let shared = Marks(frame: .zero)
    private lazy var panel = Floating(self)
    private var screen: NSScreen?
    private let word = CALayer(), piece = CALayer()
    private var middle = CGPoint.zero
    private(set) var isShowing = false
    override var isFlipped: Bool { true }

    /// Whether the window at a place is the one with the picture that is being read.
    func isOn(windowAt place: CGPoint) -> Bool {
        func window(_ place: CGPoint) -> Int {
            var number = 0
            repeat { number = NSWindow.windowNumber(at: place, belowWindowWithWindowNumber: number) } while NSApp.window(withWindowNumber: number) != nil
            return number
        }
        let start = Core.state.picture.map { flip(CGRect(origin: $0, size: .zero)).origin }
        return window(place) == window(isShowing ? middle : start ?? middle)
    }

    func show(word box: CGRect, in boxes: [CGRect]?) {
        let onScreen = flip(box)
        middle = CGPoint(x: onScreen.midX, y: onScreen.midY)
        let screen = Floating.screen(at: middle)
        if layer == nil {
            wantsLayer = true
            layer?.isGeometryFlipped = true
            layer?.sublayers = [piece, word]
        }
        if self.screen != screen {
            self.screen = screen
            panel.setFrame(screen.frame, display: false)
        }
        let origin = flip(screen.frame).origin
        func place(_ box: CGRect, _ x: CGFloat, _ y: CGFloat) -> CGRect { box.offsetBy(dx: -origin.x, dy: -origin.y).insetBy(dx: -x, dy: -y) }
        CATransaction.begin()
        CATransaction.setAnimationDuration(isShowing && !Motion.isOff ? 0.09 : 0)
        word.frame = place(box, 3, 2)
        word.cornerRadius = 5
        CATransaction.setDisableActions(true)
        word.backgroundColor = Paint.mark.withAlphaComponent(0.42).cgColor
        if let boxes {
            piece.sublayers = boxes.map {
                let layer = CALayer()
                (layer.frame, layer.cornerRadius, layer.backgroundColor) = (place($0, 6, 3), 6, Paint.mark.withAlphaComponent(0.13).cgColor)
                return layer
            }
        }
        CATransaction.commit()
        if !isShowing { panel.orderFrontRegardless() }
        isShowing = true
    }

    func clear() {
        guard isShowing else { return }
        isShowing = false
        piece.sublayers = nil
        panel.orderOut(nil)
    }

    /// A picture of what is marked, for the command line.
    func picture() -> NSImage {
        NSImage(size: bounds.size, flipped: true) { _ in
            NSGraphicsContext.current.map { self.layer?.render(in: $0.cgContext) }
            return true
        }
    }
}

/// Covers the screen while the key is held, so that a box can be drawn.
final class Veil: NSView {
    static let shared = Veil(frame: .zero)
    private lazy var panel = Floating(self)
    private var start: CGPoint?, box = CGRect.zero

    override var isFlipped: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    func show() {
        (start, box) = (nil, .zero)
        panel.setFrame(Floating.screen(at: NSEvent.mouseLocation).frame, display: true)
        panel.level = .floating
        panel.ignoresMouseEvents = App.unseen
        panel.orderFrontRegardless()
    }

    func hide() {
        guard panel.isVisible else { return }
        (start, box) = (nil, .zero)
        panel.orderOut(nil)
    }

    /// Draws a box the way the pointer would, for the command line.
    func pretend(_ box: CGRect) {
        panel.setFrame(Floating.screen(at: flip(box).origin).frame, display: true)
        let from = panel.convertPoint(fromScreen: flip(CGRect(origin: box.origin, size: .zero)).origin)
        let to = CGPoint(x: from.x + box.width, y: from.y - box.height)
        for (kind, place) in [(.leftMouseDown, from), (.leftMouseDragged, to), (.leftMouseUp, to)] as [(NSEvent.EventType, CGPoint)] {
            NSEvent.mouseEvent(with: kind, location: place, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: panel.windowNumber,
                               context: nil, eventNumber: 0, clickCount: 1, pressure: 1).map(panel.sendEvent)
        }
    }

    override func mouseDown(with event: NSEvent) {
        start = convert(event.locationInWindow, from: nil)
        Core.run("drawing")
    }

    override func mouseDragged(with event: NSEvent) {
        guard let start else { return }
        let end = convert(event.locationInWindow, from: nil)
        box = CGRect(x: min(start.x, end.x), y: min(start.y, end.y), width: abs(end.x - start.x), height: abs(end.y - start.y))
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        let origin = flip(panel.frame).origin, drawn = box.width > 8 && box.height > 8 ? box.offsetBy(dx: origin.x, dy: origin.y) : nil
        (start, box) = (nil, .zero)
        if drawn != nil || !Core.state.holding { hide() }
        Core.run("drew", ["box": drawn.map { [[$0.minX, $0.minY], [$0.width, $0.height]] } ?? NSNull()])
    }

    override func draw(_ dirty: NSRect) {
        // Fully clear windows let clicks through.
        bounds.fill(NSColor.black.withAlphaComponent(0.02))
        if start != nil { box.outline(Paint.mark, round: 6, thick: 2.5) }
    }
}
