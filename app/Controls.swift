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
func label(_ text: String, _ size: CGFloat, _ weight: NSFont.Weight = .regular, _ color: NSColor = Sakura.ink) -> NSTextField {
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

    init(_ name: String, _ kind: NSAccessibility.Role = .button, act: @escaping () -> Void) {
        (self.name, self.kind, self.act) = (name, kind, act)
        super.init(frame: .zero)
        focusRingType = .exterior
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
        setAccessibilityElement(true)
        setAccessibilityRole(kind)
        setAccessibilityLabel(name)
    }

    required init?(coder: NSCoder) { nil }

    func press() {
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
    override var round: CGFloat { style == .go ? 11 : 9 }

    init(_ name: String, _ style: Style, act: @escaping () -> Void) {
        self.style = style
        super.init(name, act: act)
    }

    required init?(coder: NSCoder) { nil }

    private var weight: NSFont.Weight { style == .plain ? .regular : .semibold }
    private var size: CGFloat { style == .go ? 16 : 15 }
    var room: CGFloat { name.width(size, weight) + (style == .go ? 52 : style == .link ? 0 : 32) }

    override func draw(_ dirty: NSRect) {
        switch style {
        case .go: bounds.fill(Sakura.go.withAlphaComponent(held ? 0.8 : 1), round: round)
        case .second: bounds.fill(hovered ? Sakura.pick : Sakura.control, round: round)
        case .plain: if hovered { bounds.fill(Sakura.control, round: round) }
        case .link: break
        }
        name.draw(in: bounds, size, weight, style == .go ? Sakura.goInk : style == .link ? Sakura.pink : Sakura.ink, style == .link ? .left : .middle)
    }
}

/// One of several choices, as a large card, a picture or a small segment.
final class Choice: Press {
    enum Look { case card(detail: String), picture(Film), segment }
    private let look: Look
    private let isOn: () -> Bool
    override var round: CGFloat { if case .segment = look { 7 } else { 12 } }

    init(_ name: String, _ look: Look, isOn: @escaping () -> Bool, act: @escaping () -> Void) {
        (self.look, self.isOn) = (look, isOn)
        super.init(name, .radioButton, act: act)
        if case .picture(let film) = look { addSubview(film) }
        if case .card(let detail) = look { setAccessibilityHelp(detail) }
    }

    required init?(coder: NSCoder) { nil }
    override func accessibilityValue() -> Any? { isOn() ? 1 : 0 }
    override func hitTest(_ point: NSPoint) -> NSView? { super.hitTest(point) == nil ? nil : self }

    override func layout() {
        super.layout()
        if case .picture(let film) = look { film.frame = CGRect(x: 2, y: 2, width: bounds.width - 4, height: bounds.height - 38) }
    }

    override func mouseEntered(with event: NSEvent) {
        super.mouseEntered(with: event)
        if case .picture(let film) = look { film.play(1) }
    }

    override func draw(_ dirty: NSRect) {
        let on = isOn()
        switch look {
        case .segment:
            if on { bounds.fill(Sakura.pick, round: round); bounds.outline(Sakura.pink, round: round, thick: 1.5) }
            name.draw(in: bounds, 14, .regular, Sakura.ink, .middle)
        case .card(let detail):
            bounds.fill(on ? Sakura.pick : Sakura.card, round: round)
            bounds.outline(on ? Sakura.pink : hovered ? Sakura.edge : Sakura.line, round: round, thick: on ? 2 : 1)
            name.draw(in: CGRect(x: 16, y: 13, width: bounds.width - 32, height: 22), 16, .semibold, Sakura.ink)
            detail.draw(in: CGRect(x: 16, y: 36, width: bounds.width - 32, height: 20), 14, .regular, Sakura.soft)
        case .picture:
            bounds.fill(Sakura.card, round: round)
            bounds.outline(on ? Sakura.pink : hovered ? Sakura.edge : Sakura.line, round: round, thick: on ? 2.5 : 1)
            name.draw(in: CGRect(x: 11, y: bounds.height - 35, width: bounds.width - 20, height: 34), 14, .semibold, Sakura.ink)
        }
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
        bounds.fill(on ? Sakura.pink : Sakura.edge, round: round)
        CGRect(x: on ? 19 : 3, y: 2.5, width: 20, height: 20).fill(on ? Sakura.goInk : .white, round: 10)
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
    override func accessibilityValueDescription() -> String? { show(value()) }
    override func accessibilityPerformIncrement() -> Bool { step(1); return true }
    override func accessibilityPerformDecrement() -> Bool { step(-1); return true }

    override func draw(_ dirty: NSRect) {
        let title = CGRect(x: 16, y: 10, width: bounds.width - 32, height: 22)
        name.draw(in: title, 15, .regular, Sakura.ink)
        show(value()).draw(in: title, 15, .regular, Sakura.soft, .right)
        let track = CGRect(x: 16, y: 45, width: bounds.width - 32, height: 5)
        let x = 25 + (value() - range.lowerBound) / (range.upperBound - range.lowerBound) * (bounds.width - 50)
        track.fill(Sakura.line, round: 2.5)
        CGRect(x: 16, y: 45, width: x - 16, height: 5).fill(Sakura.pink, round: 2.5)
        let knob = CGRect(x: x - 9, y: 38.5, width: 18, height: 18)
        knob.fill(held ? Sakura.pick : Sakura.back, round: 9)
        knob.outline(Sakura.pink, round: 9, thick: 2)
    }
}

/// A line of text that can be changed.
final class Field: NSTextField, NSTextFieldDelegate {
    private let done: (String) -> Void

    init(_ name: String, _ text: String, done: @escaping (String) -> Void) {
        self.done = done
        super.init(frame: .zero)
        stringValue = text
        placeholderString = name
        font = .systemFont(ofSize: 15)
        textColor = Sakura.ink
        (isBordered, drawsBackground, focusRingType, delegate) = (false, false, .exterior, self)
        cell?.isScrollable = true
        setAccessibilityLabel(name)
    }

    required init?(coder: NSCoder) { nil }
    func controlTextDidEndEditing(_ notification: Notification) { done(stringValue) }
}

/// A card with rows, a thin line between each two.
final class Panel: Flipped {
    private(set) var height: CGFloat = 0
    private var lines: [CGFloat] = []

    init(width: CGFloat) { super.init(frame: CGRect(x: 0, y: 0, width: width, height: 0)) }
    required init?(coder: NSCoder) { nil }

    private func begin(_ tall: CGFloat) -> CGFloat {
        if height > 0 { lines.append(height) }
        defer { height += tall }
        return height
    }

    func row(_ text: String, _ control: NSView? = nil, _ size: CGSize = .zero, soft: Bool = false) {
        let y = begin(50)
        if !text.isEmpty { put(label(text, 15, .regular, soft ? Sakura.soft : Sakura.ink), 14, y + 15, frame.width - size.width - 44, 20) }
        if let control { put(control, text.isEmpty ? 16 : frame.width - size.width - 16, y + (50 - size.height) / 2, size.width, size.height) }
    }

    func row(_ button: Button) { row("", button, CGSize(width: button.room, height: 32)) }

    func slider(_ slider: Slider) { put(slider, 0, begin(68), frame.width, 68) }

    func word(_ written: Field, _ said: Field, _ remove: Button) {
        let y = begin(48)
        put(written, 14, y + 14, 140, 20)
        put(said, 170, y + 14, frame.width - 274, 20)
        put(remove, frame.width - 100, y + 8, 90, 32)
    }

    override func draw(_ dirty: NSRect) {
        bounds.fill(Sakura.card, round: 12)
        bounds.outline(Sakura.line, round: 12)
        lines.forEach { CGRect(x: 1, y: $0, width: bounds.width - 2, height: 1).fill(Sakura.line) }
    }
}
