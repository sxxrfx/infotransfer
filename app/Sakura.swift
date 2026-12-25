import AppKit

/// The Sakura colours, each with a light and a dark side.
enum Sakura {
    private static func pair(_ light: Int, _ dark: Int) -> NSColor {
        func color(_ v: Int) -> NSColor {
            NSColor(srgbRed: CGFloat(v >> 16) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1)
        }
        let (day, night) = (color(light), color(dark))
        return NSColor(name: nil) { $0.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? night : day }
    }

    static let back = pair(0xfbf6f3, 0x1e1a21), card = pair(0xffffff, 0x2b2530), control = pair(0xf5ecee, 0x372f3c)
    static let line = pair(0xe4d4d9, 0x4a3f50), edge = pair(0x8f7584, 0x8c7b8d)
    static let ink = pair(0x2b1d29, 0xf7eef0), soft = pair(0x655260, 0xc5b6c1)
    static let pink = pair(0xb53f6d, 0xf2a7c3), pick = pair(0xf7d5e2, 0x54344a)
    static let go = pair(0x9c3360, 0xf2a7c3), goInk = pair(0xffffff, 0x2a1220)
    static let petal = pair(0xf0b6cb, 0x8d4f69), glow = pair(0xf7c3d6, 0x7a3f5a)
    static let stages = [pair(0xfbe7ea, 0x33242f), pair(0xeee6f4, 0x2c2636), pair(0xfbe9dc, 0x362a2d), pair(0xf7dfe4, 0x352530), pair(0xe2d6ee, 0x211d30)]
}

/// One piece of a moving picture, in a space 400 wide and 300 high.
struct Shape {
    enum Kind { case plain, hand, leaf }
    var x, y, w, h: CGFloat
    var r: CGFloat = 0
    var fill: NSColor?
    var stroke: NSColor?
    var thick: CGFloat = 1.2
    var alpha: CGFloat = 1
    var text = ""
    var size: CGFloat = 14
    var weight = NSFont.Weight.semibold
    var ink = Sakura.ink
    var left = false
    var kind = Kind.plain
    var turn: CGFloat = 0

    func draw(_ context: CGContext) {
        guard alpha > 0, w > 0, h > 0 else { return }
        context.saveGState()
        defer { context.restoreGState() }
        context.setAlpha(min(alpha, 1))
        let box = CGRect(x: x, y: y, width: w, height: h)
        switch kind {
        case .hand:
            let arrow = CGMutablePath()
            arrow.addLines(between: [(1, 1), (1, 17), (5, 13.4), (7.6, 19.4), (10.4, 18.2), (7.8, 12.3), (13, 12.3)].map { CGPoint(x: x + $0.0, y: y + $0.1) })
            arrow.closeSubpath()
            context.setFillColor(NSColor.black.cgColor)
            context.setStrokeColor(NSColor.white.cgColor)
            context.setLineWidth(1.4)
            context.addPath(arrow)
            context.drawPath(using: .fillStroke)
        case .leaf:
            context.translateBy(x: box.midX, y: box.midY)
            context.rotate(by: turn * .pi / 180)
            let (a, b) = (w / 2, h / 2), leaf = CGMutablePath()
            leaf.move(to: CGPoint(x: a, y: -b))
            leaf.addCurve(to: CGPoint(x: -a, y: b), control1: CGPoint(x: a, y: b * 0.7), control2: CGPoint(x: a * 0.3, y: b))
            leaf.addCurve(to: CGPoint(x: a, y: -b), control1: CGPoint(x: -a, y: -b * 0.7), control2: CGPoint(x: -a * 0.3, y: -b))
            context.addPath(leaf)
            context.setFillColor((fill ?? Sakura.petal).cgColor)
            context.fillPath()
        case .plain:
            let inner = stroke == nil ? box : box.insetBy(dx: thick / 2, dy: thick / 2)
            let round = max(0, min(r, inner.width / 2, inner.height / 2))
            let path = CGPath(roundedRect: inner, cornerWidth: round, cornerHeight: round, transform: nil)
            if let fill { context.addPath(path); context.setFillColor(fill.cgColor); context.fillPath() }
            if let stroke { context.addPath(path); context.setStrokeColor(stroke.cgColor); context.setLineWidth(thick); context.strokePath() }
            if !text.isEmpty {
                let line = NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: ink])
                let room = line.size()
                line.draw(at: CGPoint(x: left ? x : box.midX - room.width / 2, y: box.midY - room.height / 2))
            }
        }
    }
}

/// A moving picture. It plays twice, then rests on a still frame until pointed at.
final class Film: NSView {
    var scene: Scene { didSet { play(petals ? 2 : 1) } }
    private let petals: Bool
    private let back: () -> NSColor
    private var plays = 0.0, began = 0.0, now = 0.0
    private var link: CADisplayLink?

    init(_ scene: Scene, petals: Bool, back: @escaping () -> NSColor) {
        (self.scene, self.petals, self.back) = (scene, petals, back)
        super.init(frame: .zero)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    required init?(coder: NSCoder) { nil }
    override var isFlipped: Bool { true }

    override func viewDidMoveToWindow() {
        window == nil ? stop() : play(petals ? 2 : 1)
    }

    override func mouseEntered(with event: NSEvent) { play(1) }

    func play(_ times: Double) {
        stop()
        guard window != nil, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        (plays, began, now) = (times, CACurrentMediaTime(), 0)
        link = displayLink(target: self, selector: #selector(step))
        link?.add(to: .main, forMode: .common)
    }

    private func stop() {
        link?.invalidate()
        link = nil
        now = scene.still
        needsDisplay = true
    }

    @objc private func step() {
        now = CACurrentMediaTime() - began
        now > plays * scene.length() ? stop() : (needsDisplay = true)
    }

    override func draw(_ dirty: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        if !petals { NSBezierPath(roundedRect: CGRect(x: 0, y: 0, width: bounds.width, height: bounds.height + 20), xRadius: 10, yRadius: 10).addClip() }
        back().setFill()
        bounds.fill()
        if petals { Scene.petals(now, in: bounds.size).forEach { $0.draw(context) } }
        let scale = petals ? bounds.width / 433 : bounds.width / 410
        context.translateBy(x: (bounds.width - 400 * scale) / 2, y: (bounds.height - 300 * scale) / 2 + (petals ? 0 : 5 * scale))
        context.scaleBy(x: scale, y: scale)
        scene.shapes(now.truncatingRemainder(dividingBy: scene.length())).forEach { $0.draw(context) }
    }
}
