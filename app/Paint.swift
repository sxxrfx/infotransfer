import AppKit

/// The panels beside the user's work have one accent, on a light and a dark side.
enum Paint {
    static func color(_ v: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(v >> 16) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1)
    }

    private static func pair(_ light: Int, _ dark: Int) -> NSColor {
        let (day, night) = (color(light), color(dark))
        return NSColor(name: nil) { $0.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? night : day }
    }

    static let back = pair(0xf4f2ec, 0x07080b), card = pair(0xffffff, 0x13161f), control = pair(0xebe8df, 0x232733)
    static let line = pair(0xe2dfd5, 0x2b2f3b), rim = pair(0xc3bfb3, 0x3a3e4a), edge = pair(0x7a7c84, 0x7d8292)
    static let ink = pair(0x0b0d12, 0xf5f6f8), soft = pair(0x4d4f55, 0xb9bbc4)
    static let accent = pair(0x3d1ba8, 0xd5c4ff), accentInk = pair(0xf6f1ff, 0x1c1036), pick = pair(0xd5c4ff, 0x3d1ba8)
    /// Lies over the text of other apps, dark on light or light on dark.
    static let mark = color(0x7a5cff)
}

/// The tiles of the first launch, the same in light and dark. Lime is always what is heard.
enum Tile {
    static let indigo = Paint.color(0x3d1ba8), indigoInk = Paint.color(0xf6f1ff), deep = Paint.color(0x2b1166), dim = Paint.color(0x7a62cc)
    static let lime = Paint.color(0xddfb4b), limeInk = Paint.color(0x111214), limeDim = Paint.color(0x5a6426)
    static let petal = Paint.color(0xffb8da)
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
    var ink = Tile.indigo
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
            context.setFillColor((fill ?? Tile.petal).cgColor)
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
    var scene: Scene { didSet { play(2) } }
    private var plays = 0.0, began = 0.0, now = 0.0
    private var link: CADisplayLink?

    init(_ scene: Scene) {
        self.scene = scene
        super.init(frame: .zero)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    required init?(coder: NSCoder) { nil }
    override var isFlipped: Bool { true }

    override func viewDidMoveToWindow() {
        window == nil ? stop() : play(2)
    }

    override func viewDidHide() { stop() }
    override func viewDidUnhide() { play(2) }
    override func mouseEntered(with event: NSEvent) { play(1) }

    func play(_ times: Double) {
        stop()
        guard window != nil, !isHidden, !Motion.isOff else { return }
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
        let tile = CGPath(roundedRect: bounds, cornerWidth: 20, cornerHeight: 20, transform: nil)
        context.addPath(tile)
        context.clip()
        Tile.indigo.setFill()
        bounds.fill()
        Scene.petals(now, in: bounds.size).forEach { $0.draw(context) }
        let scale = bounds.width / 433
        context.translateBy(x: (bounds.width - 400 * scale) / 2, y: (bounds.height - 300 * scale) / 2)
        context.scaleBy(x: scale, y: scale)
        scene.shapes(now.truncatingRemainder(dividingBy: scene.length())).forEach { $0.draw(context) }
    }
}
