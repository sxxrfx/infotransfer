import AppKit

class Flipped: NSView {
    override var isFlipped: Bool { true }

    func put(_ view: NSView, _ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) {
        view.frame = CGRect(x: x, y: y, width: w, height: h)
        addSubview(view)
    }
}

extension CGRect {
    func fill(_ color: NSColor, round: CGFloat = 0) {
        color.setFill()
        NSBezierPath(roundedRect: self, xRadius: round, yRadius: round).fill()
    }

    func outline(_ color: NSColor, round: CGFloat, thick: CGFloat = 1) {
        color.setStroke()
        let path = NSBezierPath(roundedRect: insetBy(dx: thick / 2, dy: thick / 2), xRadius: round, yRadius: round)
        path.lineWidth = thick
        path.stroke()
    }
}

extension String {
    enum Place { case left, middle, right }

    func draw(in box: CGRect, _ size: CGFloat, _ weight: NSFont.Weight = .regular, _ color: NSColor, _ place: Place = .left) {
        let line = NSAttributedString(string: self, attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: size, weight: weight), .foregroundColor: color])
        let room = line.size()
        let x = switch place {
        case .left: box.minX
        case .middle: box.midX - room.width / 2
        case .right: box.maxX - room.width
        }
        line.draw(at: CGPoint(x: x, y: box.midY - room.height / 2))
    }

    func width(_ size: CGFloat, _ weight: NSFont.Weight = .regular) -> CGFloat {
        ceil((self as NSString).size(withAttributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: size, weight: weight)]).width)
    }
}

/// Text that is only read, by eye or by VoiceOver.
func label(_ text: String, _ size: CGFloat, _ weight: NSFont.Weight = .regular, _ color: NSColor = Paint.ink) -> NSTextField {
    let field = NSTextField(wrappingLabelWithString: text)
    field.font = .systemFont(ofSize: size, weight: weight)
    field.textColor = color
    field.isSelectable = false
    return field
}

/// Anything that can be pressed: with the pointer, the keyboard, VoiceOver or a command.
class Press: Flipped {
    let name: String
    private let kind: NSAccessibility.Role
    private let act: () -> Void
    fileprivate(set) var hovered = false { didSet { needsDisplay = true } }
    fileprivate(set) var held = false { didSet { needsDisplay = true } }
    /// Whether what is being typed is saved before this is done.
    var savesTyping = true

    init(_ name: String, _ kind: NSAccessibility.Role = .button, act: @escaping () -> Void) {
        (self.name, self.kind, self.act) = (name, kind, act)
        super.init(frame: .zero)
        focusRingType = .exterior
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self))
        setAccessibilityElement(true)
        setAccessibilityRole(kind)
        setAccessibilityLabel(name)
    }

    required init?(coder: NSCoder) { nil }

    func press() {
        if savesTyping, window?.firstResponder is NSText { window?.makeFirstResponder(nil) }
        act()
        NSAccessibility.post(element: self, notification: .valueChanged)
    }

    var round: CGFloat { 9 }
    // A click should not leave a focus ring behind.
    override var acceptsFirstResponder: Bool { NSApp.currentEvent?.type != .leftMouseDown }
    override var focusRingMaskBounds: NSRect { bounds }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: round, yRadius: round).fill() }
    override func mouseEntered(with event: NSEvent) { hovered = true }
    override func mouseExited(with event: NSEvent) { hovered = false }
    override func mouseDown(with event: NSEvent) { held = true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseUp(with event: NSEvent) {
        held = false
        if bounds.contains(convert(event.locationInWindow, from: nil)) { press() }
    }

    override func keyDown(with event: NSEvent) {
        switch event.keyCode {
        case 36, 49, 76: press()
        case 123, 126: step(-1)
        case 124, 125: step(1)
        default: super.keyDown(with: event)
        }
    }

    /// Arrow keys move between choices that belong together.
    func step(_ by: Int) {
        guard kind == .radioButton, let group = superview?.subviews.compactMap({ $0 as? Press }).filter({ $0.kind == .radioButton }),
              let here = group.firstIndex(of: self) else { return }
        let next = group[(here + by + group.count) % group.count]
        window?.makeFirstResponder(next)
        next.press()
    }

    override func accessibilityPerformPress() -> Bool {
        press()
        return true
    }
}

final class Button: Press {
    enum Style { case go, plain, second, link }
    private let style: Style
    override var round: CGFloat { 10 }

    init(_ name: String, _ style: Style, act: @escaping () -> Void) {
        self.style = style
        super.init(name, act: act)
    }

    required init?(coder: NSCoder) { nil }

    private var weight: NSFont.Weight { style == .plain ? .regular : .semibold }
    var room: CGFloat { name.width(15, weight) + (style == .go ? 52 : style == .link ? 0 : 32) }

    override func draw(_ dirty: NSRect) {
        switch style {
        case .go: bounds.fill(Paint.accent.withAlphaComponent(held ? 0.8 : 1), round: round)
        case .second: bounds.fill(hovered ? Paint.line : Paint.control, round: round)
        case .plain: if hovered { bounds.fill(Paint.control, round: round) }
        case .link: break
        }
        name.draw(in: bounds, 15, weight, style == .go ? Paint.accentInk : style == .link ? Paint.accent : Paint.ink, style == .link ? .left : .middle)
    }
}

/// One of several choices, as a small segment or as a chip on the reading bar.
final class Choice: Press {
    enum Look { case segment, chip }
    private let look: Look
    private let isOn: () -> Bool
    override var round: CGFloat { look == .chip ? 14 : 8 }

    init(_ name: String, _ look: Look, isOn: @escaping () -> Bool, act: @escaping () -> Void) {
        (self.look, self.isOn) = (look, isOn)
        super.init(name, .radioButton, act: act)
    }

    required init?(coder: NSCoder) { nil }
    override func accessibilityValue() -> Any? { isOn() ? 1 : 0 }

    override func draw(_ dirty: NSRect) {
        let on = isOn()
        if on || hovered { bounds.fill(on ? Paint.accent : look == .chip ? Paint.control : Paint.line, round: round) }
        name.draw(in: bounds, 15, on ? .semibold : .regular, on ? Paint.accentInk : Paint.ink, .middle)
    }
}

final class Segments: Flipped {
    init(_ choices: [Choice]) {
        super.init(frame: .zero)
        var x: CGFloat = 3
        for choice in choices {
            let wide = choice.name.width(15, .semibold) + 24
            put(choice, x, 3, wide, 28)
            x += wide
        }
        frame.size = CGSize(width: x + 3, height: 34)
    }

    required init?(coder: NSCoder) { nil }
    override func draw(_ dirty: NSRect) { bounds.fill(Paint.control, round: 11) }
}

final class Round: Press {
    enum Sign { case play, pause, minus, plus }
    private let sign: Sign
    override var round: CGFloat { 19 }

    init(_ name: String, _ sign: Sign, act: @escaping () -> Void) {
        self.sign = sign
        super.init(name, act: act)
        toolTip = name
    }

    required init?(coder: NSCoder) { nil }

    override func draw(_ dirty: NSRect) {
        if hovered { bounds.fill(held ? Paint.line : Paint.control, round: round) }
        let (x, y) = (bounds.midX, bounds.midY)
        switch sign {
        case .play:
            let path = NSBezierPath()
            path.move(to: CGPoint(x: x - 4, y: y - 6.5))
            path.line(to: CGPoint(x: x - 4, y: y + 6.5))
            path.line(to: CGPoint(x: x + 7, y: y))
            Paint.ink.setFill()
            path.fill()
        case .pause: for left in [x - 5.2, x + 1.6] { CGRect(x: left, y: y - 6, width: 3.6, height: 12).fill(Paint.ink, round: 1) }
        case .plus: CGRect(x: x - 1, y: y - 6, width: 2, height: 12).fill(Paint.ink, round: 1); fallthrough
        case .minus: CGRect(x: x - 6, y: y - 1, width: 12, height: 2).fill(Paint.ink, round: 1)
        }
    }
}

/// A sentence with words in it that can be changed.
final class Sentence: Flipped {
    enum Piece: Equatable {
        case plain(String)
        /// What is shown, the setting it stands for, and that setting's name.
        case word(String, part: String, name: String)
    }

    /// How far apart the lines are, for the underlines and the ground of the open word.
    private static let line: CGFloat = 1.36

    private final class Word: Press {
        override var round: CGFloat { 6 }
        override func draw(_ dirty: NSRect) {}
    }

    private let store = NSTextStorage(), layout = NSLayoutManager(), room: NSTextContainer
    private let size: CGFloat, open: (String) -> Void
    private var pieces: [Piece] = [], now = "", words: [(range: NSRange, part: String, view: Word)] = []

    init(_ size: CGFloat, width: CGFloat, open: @escaping (String) -> Void) {
        (self.size, self.open, room) = (size, open, NSTextContainer(size: CGSize(width: width, height: 1000)))
        super.init(frame: CGRect(x: 0, y: 0, width: width, height: 10))
        room.lineFragmentPadding = 0
        layout.addTextContainer(room)
        store.addLayoutManager(layout)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
    }

    required init?(coder: NSCoder) { nil }

    /// The largest size at which the pieces fit.
    static func largest(_ pieces: [Piece], in room: CGSize, _ most: CGFloat) -> CGFloat {
        stride(from: most, to: 20, by: -1).first {
            let view = Sentence($0, width: room.width) { _ in }
            view.show(pieces, open: "")
            return view.frame.height <= room.height
        } ?? 20
    }

    /// Shows other words; the one that is open lies on the accent.
    func show(_ new: [Piece], open now: String) {
        guard new != pieces || now != self.now else { return }
        (pieces, self.now) = (new, now)
        let style = NSMutableParagraphStyle()
        (style.minimumLineHeight, style.maximumLineHeight) = (size * Self.line, size * Self.line)
        let text = NSMutableAttributedString()
        func add(_ part: String, _ color: NSColor) {
            text.append(NSAttributedString(string: part, attributes: [.font: NSFont.systemFont(ofSize: size, weight: .semibold), .kern: size * -0.026, .paragraphStyle: style, .foregroundColor: color]))
        }
        var old = words, wide: [Int] = []
        words = []
        for piece in new {
            switch piece {
            case .plain(let part): add(part, Paint.soft)
            case .word(let part, let setting, let name):
                let start = text.length
                // Room for the ground of the open word, before it and before a comma.
                for at in [start - 1, start + part.utf16.count - 1] where at >= 0 { wide.append(at) }
                // A word that can be pressed stays on one line.
                add(part.replacingOccurrences(of: " ", with: "\u{a0}"), setting == now ? Paint.accentInk : Paint.accent)
                let view = old.first { $0.part == setting }?.view ?? Word(name) { [weak self] in self?.open(setting) }
                view.setAccessibilityLabel("\(name): \(part)")
                words.append((NSRange(location: start, length: text.length - start), setting, view))
                old.removeAll { $0.part == setting }
            }
        }
        old.forEach { $0.view.removeFromSuperview() }
        for at in wide { text.addAttribute(.kern, value: size * 0.05, range: NSRange(location: at, length: 1)) }
        store.setAttributedString(text)
        setAccessibilityLabel(text.string)
        layout.ensureLayout(for: room)
        frame.size.height = ceil(layout.usedRect(for: room).height)
        for word in words {
            let box = layout.boundingRect(forGlyphRange: layout.glyphRange(forCharacterRange: word.range, actualCharacterRange: nil), in: room)
            word.view.frame = CGRect(x: box.minX - size * 0.11, y: box.maxY - size * 1.1, width: box.width + size * 0.13, height: size * 1.22)
            if word.view.superview == nil { addSubview(word.view) }
        }
        needsDisplay = true
    }

    override func draw(_ dirty: NSRect) {
        for word in words {
            let box = word.view.frame
            if word.part == now { box.fill(Paint.accent, round: size * 0.2); continue }
            CGRect(x: box.minX + size * 0.11, y: box.maxY - 2.5, width: box.width - size * 0.16, height: 2.5).fill(Paint.accent, round: 1)
        }
        layout.drawGlyphs(forGlyphRange: layout.glyphRange(for: room), at: .zero)
    }
}

final class Switch: Press {
    private let isOn: () -> Bool
    override var round: CGFloat { 12.5 }

    init(_ name: String, isOn: @escaping () -> Bool, act: @escaping () -> Void) {
        self.isOn = isOn
        super.init(name, .checkBox, act: act)
        setAccessibilitySubrole(.switch)
    }

    required init?(coder: NSCoder) { nil }
    override func accessibilityValue() -> Any? { isOn() ? 1 : 0 }

    override func draw(_ dirty: NSRect) {
        let on = isOn()
        bounds.fill(on ? Paint.accent : Paint.edge, round: round)
        CGRect(x: on ? 19 : 3, y: 2.5, width: 20, height: 20).fill(on ? Paint.accentInk : .white, round: 10)
    }
}

final class Slider: Press {
    private let range: ClosedRange<Double>, notch: Double
    private let value: () -> Double, show: (Double) -> String, set: (Double) -> Void

    init(_ name: String, _ range: ClosedRange<Double>, notch: Double, value: @escaping () -> Double, show: @escaping (Double) -> String, set: @escaping (Double) -> Void) {
        (self.range, self.notch, self.value, self.show, self.set) = (range, notch, value, show, set)
        super.init(name, .slider, act: {})
        setAccessibilityMinValue(range.lowerBound)
        setAccessibilityMaxValue(range.upperBound)
    }

    required init?(coder: NSCoder) { nil }

    private func move(to new: Double) {
        let new = min(range.upperBound, max(range.lowerBound, (new / notch).rounded() * notch))
        guard abs(new - value()) > notch / 2 else { return }
        set(new)
        needsDisplay = true
        NSAccessibility.post(element: self, notification: .valueChanged)
    }

    private func follow(_ event: NSEvent) {
        let x = convert(event.locationInWindow, from: nil).x
        move(to: range.lowerBound + (x - 25) / (bounds.width - 50) * (range.upperBound - range.lowerBound))
    }

    override func mouseDown(with event: NSEvent) { held = true; follow(event) }
    override func mouseDragged(with event: NSEvent) { follow(event) }
    override func mouseUp(with event: NSEvent) { held = false }
    override func press() {}
    override func step(_ by: Int) { move(to: value() + Double(by) * notch) }
    override func keyDown(with event: NSEvent) {
        // Up means more, unlike in a list of choices.
        switch event.keyCode {
        case 126: step(1)
        case 125: step(-1)
        default: super.keyDown(with: event)
        }
    }

    override func accessibilityValue() -> Any? { value() }
    override func setAccessibilityValue(_ new: Any?) {
        if let new = (new as? NSNumber)?.doubleValue ?? (new as? String).flatMap(Double.init) { move(to: new) }
    }
    override func accessibilityValueDescription() -> String? { show(value()) }
    override func accessibilityPerformIncrement() -> Bool { step(1); return true }
    override func accessibilityPerformDecrement() -> Bool { step(-1); return true }

    override func draw(_ dirty: NSRect) {
        let title = CGRect(x: 16, y: 10, width: bounds.width - 32, height: 22)
        name.draw(in: title, 15, .regular, Paint.ink)
        show(value()).draw(in: title, 15, .regular, Paint.soft, .right)
        let track = CGRect(x: 16, y: 45, width: bounds.width - 32, height: 5)
        let x = 25 + (value() - range.lowerBound) / (range.upperBound - range.lowerBound) * (bounds.width - 50)
        track.fill(Paint.line, round: 2.5)
        CGRect(x: 16, y: 45, width: x - 16, height: 5).fill(Paint.accent, round: 2.5)
        let knob = CGRect(x: x - 9, y: 38.5, width: 18, height: 18)
        knob.fill(held ? Paint.control : Paint.card, round: 9)
        knob.outline(Paint.accent, round: 9, thick: 2.5)
    }
}

final class Field: NSTextField, NSTextFieldDelegate {
    private let done: (String) -> Void
    /// The saved word that this field belongs to; nothing for a new one.
    var word: String
    /// The other field of the same word.
    weak var other: Field?

    init(_ name: String, _ text: String, of word: String, done: @escaping (String) -> Void) {
        (self.done, self.word) = (done, word)
        super.init(frame: .zero)
        stringValue = text
        placeholderString = name
        font = .systemFont(ofSize: 15)
        textColor = Paint.ink
        (isBordered, drawsBackground, focusRingType, delegate) = (false, false, .exterior, self)
        cell?.isScrollable = true
        cell?.lineBreakMode = .byTruncatingTail
        toolTip = text.isEmpty ? nil : text
        setAccessibilityLabel(name)
    }

    required init?(coder: NSCoder) { nil }

    func controlTextDidEndEditing(_ notification: Notification) {
        done(stringValue)
        DispatchQueue.main.async(execute: Windows.shared.refresh)
    }

    /// Return saves the word, or goes to the field that is still empty.
    func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
        guard command == #selector(insertNewline) else { return false }
        window?.makeFirstResponder(other?.stringValue == "" ? other : nil)
        return true
    }
}

/// A card with rows, a thin line between each two.
final class Panel: Flipped {
    private(set) var height: CGFloat = 0
    private var lines: [CGFloat] = [], fields: [CGRect] = []

    init(width: CGFloat) { super.init(frame: CGRect(x: 0, y: 0, width: width, height: 0)) }
    required init?(coder: NSCoder) { nil }

    private func begin(_ tall: CGFloat) -> CGFloat {
        if height > 0 { lines.append(height) }
        defer { height += tall }
        return height
    }

    func row(_ text: String, _ control: NSView? = nil, _ size: CGSize = .zero, soft: Bool = false) {
        // A control that leaves no room for its name goes below it.
        let isWide = control != nil && text.width(15) + size.width + 48 > frame.width
        let y = begin(isWide ? 90 : 50), left = isWide ? 16 : frame.width - size.width - 16
        put(label(text, 15, .regular, soft ? Paint.soft : Paint.ink), 14, y + 15, frame.width - (isWide ? 28 : size.width + 44), 20)
        if let control { put(control, left, y + (isWide ? 42 : (50 - size.height) / 2), size.width, size.height) }
    }

    func row(_ button: Button, _ other: Button? = nil) {
        let y = begin(50)
        put(button, 16, y + 9, button.room, 32)
        if let other { put(other, frame.width - other.room - 16, y + 9, other.room, 32) }
    }

    func slider(_ slider: Slider) { put(slider, 0, begin(68), frame.width, 68) }

    func word(_ written: Field, _ said: Field, _ remove: Button) {
        (written.other, said.other) = (said, written)
        let y = begin(48)
        for (field, x, wide) in [(written, 14, 146), (said, 168, frame.width - 276)] as [(Field, CGFloat, CGFloat)] {
            fields.append(CGRect(x: x, y: y + 8, width: wide, height: 32))
            put(field, x + 8, y + 14, wide - 16, 20)
        }
        put(remove, frame.width - 100, y + 8, 90, 32)
    }

    override func draw(_ dirty: NSRect) {
        bounds.fill(Paint.card, round: 20)
        fields.forEach { $0.fill(Paint.control, round: 8) }
        lines.forEach { CGRect(x: 16, y: $0, width: bounds.width - 32, height: 1).fill(Paint.line) }
    }
}
