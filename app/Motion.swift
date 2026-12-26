import AppKit

/// Everything moves on one curve, and only when it first appears. What is there is true from the
/// first moment: only its picture arrives.
enum Motion {
    static var isOff: Bool { App.still || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    static let curtain = 0.48, long = 0.9, count = 0.95

    /// Slides a view up to where it already is. It lies in a flipped view, so more is further down.
    static func rise(_ view: NSView, by way: CGFloat, _ seconds: Double = long, after delay: Double = 0) {
        view.wantsLayer = true
        guard !isOff, let layer = view.layer else { return }
        let move = CABasicAnimation(keyPath: "transform.translation.y")
        (move.fromValue, move.toValue, move.duration) = (way, 0, seconds)
        (move.beginTime, move.fillMode) = (CACurrentMediaTime() + delay, .backwards)
        move.timingFunction = CAMediaTimingFunction(controlPoints: 0.22, 1, 0.36, 1)
        layer.add(move, forKey: "rise")
    }

    /// The same curve, for what is drawn by hand.
    static func eased(_ t: Double, _ power: Double = 5) -> Double { 1 - pow(1 - min(1, max(0, t)), power) }
}

/// Hides what has not risen into it yet.
final class Mask: Flipped {
    init(_ view: NSView) {
        super.init(frame: .zero)
        (wantsLayer, clipsToBounds) = (true, true)
        view.autoresizingMask = [.width, .height]
        addSubview(view)
    }

    required init?(coder: NSCoder) { nil }
}

/// A sentence as large as its room allows.
func headline(_ text: String, _ room: CGSize) -> NSTextField {
    func set(_ size: CGFloat) -> NSAttributedString {
        let style = NSMutableParagraphStyle()
        (style.minimumLineHeight, style.maximumLineHeight) = (size * 1.05, size * 1.05)
        return NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: size, weight: .bold), .kern: size * -0.026, .paragraphStyle: style, .foregroundColor: Paint.ink])
    }
    // A label keeps 2 points free on both sides.
    let field = label(text, 15), size = largest(76, in: CGSize(width: room.width - 4, height: room.height), set)
    field.attributedStringValue = set(size)
    return field
}

/// The largest size at which a text fits, with every word whole.
func largest(_ most: CGFloat, in room: CGSize, _ set: (CGFloat) -> NSAttributedString) -> CGFloat {
    var size = most
    while size > 15 {
        let text = set(size), whole = text.boundingRect(with: CGSize(width: room.width, height: .infinity), options: .usesLineFragmentOrigin)
        let words = text.string.split(separator: " ").map { NSAttributedString(string: String($0), attributes: text.attributes(at: 0, effectiveRange: nil)).size().width }
        if whole.height <= room.height, words.max() ?? 0 <= room.width { break }
        size -= 1
    }
    return size
}

/// How the practice sentence went: the wait for the first sound, and a column for each word.
final class Result: Press {
    let story: Core.Practised
    private let most: Int
    private var chosen: Int? { didSet { if chosen != oldValue { needsDisplay = true } } }
    private var began = 0.0, link: CADisplayLink?, settled: () -> Void = {}
    override var round: CGFloat { 20 }

    init(_ story: Core.Practised) {
        self.story = story
        most = story.words.indices.max { story.words[$0].seconds < story.words[$1].seconds } ?? 0
        super.init("How long each word was", .slider, act: {})
        wantsLayer = true
    }

    required init?(coder: NSCoder) { nil }

    /// Comes up over the picture. The number and the columns follow it.
    func enter(then settled: @escaping () -> Void) {
        guard !Motion.isOff else { return settled() }
        self.settled = settled
        Motion.rise(self, by: bounds.height + 16, Motion.curtain)
        began = CACurrentMediaTime() + 0.24
        link = displayLink(target: self, selector: #selector(tick))
        link?.add(to: .main, forMode: .common)
    }

    override func viewDidMoveToWindow() { if window == nil { rest() } }

    private func rest() {
        link?.invalidate()
        link = nil
        needsDisplay = true
    }

    @objc private func tick() {
        guard CACurrentMediaTime() - began > Motion.count + 0.04 * Double(story.words.count) else { return needsDisplay = true }
        rest()
        settled()
    }

    // MARK: Pointing

    private func said(_ i: Int) -> String { "\(story.words[i].text), \(String(format: "%.2f", story.words[i].seconds)) s" }
    override func accessibilityValueDescription() -> String? { story.words.isEmpty ? nil : said(chosen ?? most) }
    override func accessibilityValue() -> Any? { chosen ?? most }
    override func accessibilityPerformIncrement() -> Bool { step(1); return true }
    override func accessibilityPerformDecrement() -> Bool { step(-1); return true }
    override func press() {}
    override func step(_ by: Int) {
        guard !story.words.isEmpty else { return }
        chosen = min(story.words.count - 1, max(0, (chosen ?? most) + by))
        NSAccessibility.post(element: self, notification: .valueChanged)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        guard trackingAreas.count < 2 else { return }
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseMoved(with event: NSEvent) {
        let at = convert(event.locationInWindow, from: nil)
        chosen = columns.firstIndex { at.x >= $0.minX - gap / 2 && at.x < $0.maxX + gap / 2 && at.y > floor - tall }
    }
    override func mouseExited(with event: NSEvent) { chosen = nil }

    // MARK: Drawing

    private var gap: CGFloat { 6 }
    private var floor: CGFloat { bounds.height - 34 }
    private var tall: CGFloat { bounds.height * 0.42 }

    private var columns: [CGRect] {
        let count = CGFloat(story.words.count), wide = min(56, (bounds.width - 68 - gap * (count - 1)) / count)
        let longest = max(0.01, story.words.map(\.seconds).max() ?? 0)
        return story.words.enumerated().map { i, word in
            let high = max(5, tall * word.seconds / longest)
            return CGRect(x: 34 + CGFloat(i) * (wide + gap), y: floor - high, width: wide, height: high)
        }
    }

    override func draw(_ dirty: NSRect) {
        bounds.fill(Tile.lime, round: 20)
        let since = link == nil ? .infinity : CACurrentMediaTime() - began, room = bounds.width - 68

        // The unit stays where it is while the digits count up.
        let wait = Int(story.firstSoundMs.rounded())
        func set(_ text: String, _ size: CGFloat) -> NSAttributedString {
            NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: size, weight: .bold), .kern: size * -0.05, .foregroundColor: Tile.limeInk])
        }
        let size = largest(200, in: CGSize(width: room, height: bounds.height * 0.36)) { set("\(wait)\u{a0}ms", $0) }
        let font = NSFont.systemFont(ofSize: size, weight: .bold), left = 34 - size * 0.06
        // The empty strip above the digits does not count as distance to the edge.
        let top = 48 - (font.ascender - font.capHeight)
        set("\(Int(Double(wait) * Motion.eased(since / Motion.count, 4)))", size).draw(at: CGPoint(x: left, y: top))
        set("ms", size).draw(at: CGPoint(x: left + set("\(wait)\u{a0}", size).size().width, y: top))
        "from your key to Heart’s first sound".draw(in: CGRect(x: 34, y: top + font.ascender + 18, width: room, height: 24), 15, .semibold, Tile.limeInk)

        guard !story.words.isEmpty else { return }
        let columns = columns, shown = chosen ?? most
        for (i, column) in columns.enumerated() {
            let grown = max(5, column.height * Motion.eased((since - 0.04 * Double(i)) / Motion.long))
            CGRect(x: column.minX, y: floor - grown, width: column.width, height: grown).fill(i == shown ? Tile.indigo : Tile.limeDim, round: 7)
        }
        guard since > Motion.long else { return }
        let text = said(shown), wide = text.width(15, .semibold), column = columns[shown]
        text.draw(in: CGRect(x: min(max(34, column.midX - wide / 2), bounds.width - 34 - wide), y: column.minY - 28, width: wide, height: 22), 15, .semibold, Tile.indigo)
    }
}
