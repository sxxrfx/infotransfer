import AppKit
import ServiceManagement

/// The two windows. Each is built when opened and gone when closed.
final class Windows: NSObject, NSWindowDelegate {
    static let shared = Windows()
    private(set) var window: NSWindow?
    private(set) var name: String?
    private(set) var step = 0
    /// The sentence to try the key on, while it is shown.
    private(set) weak var practice: NSTextView?
    private var film: Film?
    private var built = ""
    private var adding = false

    private var settings: Core.Settings { Core.state.settings }

    func open(_ name: String, step: Int = 0) {
        if self.name != name { close() }
        self.step = min(4, max(0, step))
        self.name = name
        if window == nil {
            let screen = (NSScreen.main ?? NSScreen.screens[0]).visibleFrame.size
            let size = name == "welcome"
                ? CGSize(width: min(1400, max(900, screen.width * 0.76)), height: min(900, max(600, screen.height * 0.78)))
                : CGSize(width: 580, height: min(690, screen.height * 0.9))
            let window = Window(contentRect: CGRect(origin: .zero, size: size), styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: false)
            window.title = name == "welcome" ? "Welcome to InfoTransfer" : "InfoTransfer Settings"
            (window.titleVisibility, window.titlebarAppearsTransparent, window.isReleasedWhenClosed) = (.hidden, true, false)
            window.isMovableByWindowBackground = true
            window.backgroundColor = Sakura.back
            window.delegate = self
            let content = Flipped(frame: CGRect(origin: .zero, size: size))
            window.contentView = content
            // On a bigger screen everything in the welcome grows with the window.
            if name == "welcome" { content.setBoundsSize(CGSize(width: size.width * 676 / size.height, height: 676)) }
            window.center()
            self.window = window
        }
        build()
        guard !App.unseen else {
            window?.alphaValue = 0
            window?.ignoresMouseEvents = true
            window?.orderBack(nil)
            return
        }
        NSApp.activate()
        window?.makeKeyAndOrderFront(nil)
    }

    func close() { window?.close() }

    func windowWillClose(_ notification: Notification) {
        if name == "welcome", !settings.welcomed { Core.run("set", ["welcomed": true]) }
        window?.makeFirstResponder(nil)
        window?.contentView = nil
        (window, name, film, built, adding) = (nil, nil, nil, "", false)
        after(1) { App.tidy() }
    }

    /// Draws again after a change; builds again only when there is something else to show.
    func refresh() {
        guard let window else { return }
        built == shape ? window.contentView?.redraw() : build()
    }

    /// Says which controls the window has now.
    private var shape: String {
        name == "welcome" ? "\(step) \(Eyes.allowed) \(settings.key) \(playing)" : "\(settings.ownWords) \(Eyes.allowed) \(adding) \(playing)"
    }

    private var playing: Bool { Core.state.busy }
    private var sample: Button { Button(playing ? "Stop the sample" : "Hear a sample", .link) { [self] in Core.run(playing ? "stop" : "sample") } }

    private func build() {
        guard let content = window?.contentView as? Flipped else { return }
        built = shape
        let focused = (window?.firstResponder as? Press)?.name
        name == "welcome" ? welcome(content) : preferences(content)
        content.redraw()
        if let focused, let view = content.find(focused) { window?.makeFirstResponder(view) }
    }

    private func choice(_ name: String, _ look: Choice.Look, _ setting: String, _ value: String) -> Choice {
        let now = { setting == "key" ? Core.state.settings.key : Core.state.settings.mode }
        return Choice(name, look, isOn: { now() == value }) { [self] in
            Core.run("set", [setting: value])
            if setting == "mode", self.name == "welcome" { film?.scene = .named(value) }
        }
    }

    private func sliders(_ panel: Panel) {
        panel.slider(Slider("Speed", 0.75...2, notch: 0.05, value: { Core.state.settings.speed }, show: speedText) { Core.run("set", ["speed": $0]) })
        panel.slider(Slider("Silence between paragraphs", 0...2, notch: 0.1, value: { Core.state.settings.silence }, show: { String(format: "%.1f s", $0) }) { Core.run("set", ["silence": $0]) })
    }

    // MARK: Welcome

    private func go(to step: Int) {
        guard step < 5 else { return close() }
        self.step = step
        build()
    }

    private func welcome(_ content: Flipped) {
        let size = content.bounds.size, stage = (size.width * 0.51).rounded(), wide = size.width - stage - 96, x = stage + 48
        let fn = settings.key == "fn"
        content.subviews.filter { $0 !== film }.forEach { $0.removeFromSuperview() }

        let scene = ["select", "key", settings.mode, "pace", "menu"][step]
        if let film {
            if film.accessibilityIdentifier() != scene { film.scene = .named(scene) }
        } else {
            let film = Film(.named(scene), petals: true) { [weak self] in Sakura.stages[self?.step ?? 0] }
            content.put(film, 0, 0, stage, size.height)
            self.film = film
        }
        film?.setAccessibilityIdentifier(scene)

        var y: CGFloat = 72
        func add(_ view: NSView, _ height: CGFloat, gap: CGFloat = 0) {
            content.put(view, x, y, wide, height)
            y += height + gap
        }
        func words(_ text: String, _ size: CGFloat, _ weight: NSFont.Weight, _ color: NSColor, gap: CGFloat) {
            let view = label(text, size, weight, color)
            add(view, ceil(view.sizeThatFits(CGSize(width: wide, height: 400)).height), gap: gap)
        }

        let (title, lead) = [
            ("Hear any text on your Mac", "Select it, tap one key, and Heart reads it aloud. Nothing you read leaves this Mac."),
            ("Pick your key", "One tap reads. Another tap pauses. Esc stops."),
            ("When nothing is selected", "Selected text comes first. Without it, the key can:"),
            ("Set a comfortable pace", "The picture and the voice both follow."),
            ("Try it here", "Select this sentence and tap \(fn ? "Fn" : "right Option")."),
        ][step]
        words(title, 32, .semibold, Sakura.ink, gap: 12)
        words(lead, 17, .regular, Sakura.soft, gap: 24)

        switch step {
        case 0:
            let panel = Panel(width: wide), text = wide - 36
            let head = label(Eyes.allowed ? "InfoTransfer can see what you select" : "First, let it see what you select", 15, .semibold)
            let body = label(Eyes.allowed ? "You can turn this off again in System Settings." : "macOS asks you to allow this. Turn on InfoTransfer in the list that opens.", 15, .regular, Sakura.soft)
            let tall = ceil(body.sizeThatFits(CGSize(width: text, height: 200)).height)
            panel.put(head, 18, 18, text, 20)
            panel.put(body, 18, 42, text, tall)
            if !Eyes.allowed {
                let button = Button("Open the list", .second) { Eyes.ask() }
                panel.put(button, 18, 56 + tall, button.room, 38)
            }
            add(panel, tall + (Eyes.allowed ? 60 : 112))
        case 1:
            add(choice("Right Option ⌥", .card(detail: "Beside the space bar"), "key", "option"), 68, gap: 10)
            add(choice("Fn", .card(detail: "Bottom left corner of the keyboard"), "key", "fn"), 68)
        case 2:
            for mode in Self.modes { add(choice(mode.long, .card(detail: mode.detail), "mode", mode.value), 68, gap: 10) }
        case 3:
            let panel = Panel(width: wide)
            sliders(panel)
            add(panel, panel.height, gap: 10)
            let button = sample
            content.put(button, x, y, button.room, 32)
        default:
            let panel = Panel(width: wide), text = NSTextView(frame: CGRect(x: 0, y: 0, width: wide - 36, height: 10))
            text.string = "The first warm week of spring brings the cherry trees into flower, all at once."
            (text.isEditable, text.drawsBackground, text.font, text.textColor) = (false, false, .systemFont(ofSize: 19), Sakura.ink)
            text.textContainer?.lineFragmentPadding = 0
            text.selectedTextAttributes = [.backgroundColor: Sakura.pick]
            text.setAccessibilityLabel("A sentence to try")
            text.sizeToFit()
            panel.put(text, 18, 16, wide - 36, text.frame.height)
            practice = text
            add(panel, text.frame.height + 32, gap: 18)
            words("InfoTransfer lives in the menu bar. Look there for settings, or to read what you have copied.", 15, .regular, Sakura.soft, gap: 0)
        }

        let foot = size.height - 32 - 42
        let next = Button(step < 4 ? "Continue" : "Done", .go) { [self] in go(to: step + 1) }
        content.put(next, x + wide - next.room, foot, next.room, 42)
        if step > 0 {
            let back = Button("Back", .plain) { [self] in go(to: step - 1) }
            content.put(back, x + wide - next.room - back.room - 4, foot, back.room, 42)
        }
        var dot = x - 4
        for i in 0..<5 {
            let wide: CGFloat = i == step ? 30 : 16
            content.put(Dot("Step \(i + 1)", isOn: i == step) { [self] in go(to: i) }, dot, foot + 9, wide, 24)
            dot += wide + 2
        }
    }

    // MARK: Settings

    private static let modes = [
        (value: "point", long: "Read what you point at", detail: "The paragraph under the pointer", short: "Point at it"),
        (value: "pick", long: "Number the sections", detail: "Press a number to hear that one", short: "Number sections"),
        (value: "area", long: "Let you draw a box", detail: "Works on pictures and scans too", short: "Draw a box"),
    ]

    private func preferences(_ content: Flipped) {
        let old = content.subviews.first as? NSScrollView, scroll = old ?? NSScrollView(frame: content.bounds)
        let place = scroll.contentView.bounds.origin
        let page = Flipped(), wide = content.bounds.width - 64
        (scroll.drawsBackground, scroll.hasVerticalScroller, scroll.automaticallyAdjustsContentInsets) = (false, true, false)
        var y: CGFloat = 52
        func section(_ title: String) {
            page.put(label(title, 14, .semibold, Sakura.soft), 30, y, wide, 18)
            y += 26
        }
        func add(_ panel: Panel) {
            page.put(panel, 32, y, wide, panel.height)
            y += panel.height + 22
        }

        if !Eyes.allowed {
            let panel = Panel(width: wide), button = Button("Open the list", .second) { Eyes.ask() }
            panel.row("InfoTransfer can't see selected text yet", button, CGSize(width: button.room, height: 34))
            add(panel)
        }

        section("Reading key")
        let keys = Segments([choice("Right ⌥", .segment, "key", "option"), choice("Fn", .segment, "key", "fn")])
        let key = Panel(width: wide)
        key.row("Key", keys, keys.frame.size)
        add(key)

        section("When nothing is selected")
        let each = (wide - 20) / 3
        for (i, mode) in Self.modes.enumerated() {
            let film = Film(.named(mode.value), petals: false) { Sakura.stages[0] }
            page.put(choice(mode.short, .picture(film), "mode", mode.value), 32 + CGFloat(i) * (each + 10), y, each, 162)
        }
        y += 172
        let carry = Panel(width: wide)
        carry.row("Carry on to the end of the page", flip("Carry on to the end of the page", "carry_on") { Core.state.settings.carryOn }, Self.switchSize)
        add(carry)

        section("Voice")
        let voice = Panel(width: wide)
        sliders(voice)
        voice.row("Softer sound", flip("Softer sound", "softer") { Core.state.settings.softer }, Self.switchSize)
        voice.row(sample)
        add(voice)

        section("Say it my way")
        let words = Panel(width: wide)
        for word in settings.ownWords { row(words, word) }
        if adding { row(words, Core.Word(word: "", say: "")) }
        if settings.ownWords.isEmpty, !adding { words.row("Add a word that Heart gets wrong.", soft: true) }
        words.row(Button("Add a word", .link) { [self] in
            adding = true
            build()
            if let field = (window?.contentView?.everything.compactMap { $0 as? Field })?.suffix(2).first { window?.makeFirstResponder(field) }
        })
        add(words)

        section("This Mac")
        let mac = Panel(width: wide), access = Button(Eyes.allowed ? "Allowed" : "Not allowed", .second) { Eyes.ask() }
        mac.row("Open when I log in", Switch("Open when I log in", isOn: { SMAppService.mainApp.status == .enabled }) { [self] in
            let app = SMAppService.mainApp
            do { try app.status == .enabled ? app.unregister() : app.register() } catch {
                Core.run("tell", ["text": "macOS did not allow this change. Look under Login Items in System Settings."])
            }
            window?.contentView?.redraw()
        }, Self.switchSize)
        mac.row("Selected text and screen", access, CGSize(width: access.room, height: 34))
        mac.row(Button("Show the welcome again", .link) { [self] in open("welcome") })
        add(mac)

        page.frame = CGRect(x: 0, y: 0, width: content.bounds.width, height: y + 6)
        scroll.documentView = page
        if old == nil { content.addSubview(scroll) }
        page.scroll(place)
    }

    private static let switchSize = CGSize(width: 42, height: 25)

    private func flip(_ name: String, _ setting: String, isOn: @escaping () -> Bool) -> Switch {
        Switch(name, isOn: isOn) { Core.run("set", [setting: !isOn()]) }
    }

    private func row(_ panel: Panel, _ word: Core.Word) {
        var now = word
        let save = { [self] in
            guard now != word else { return }
            if !word.word.isEmpty, now.word != word.word { Core.run("forget", ["word": word.word]) }
            if !now.word.isEmpty, !now.say.isEmpty {
                adding = adding && !word.word.isEmpty
                Core.run("say-as", ["word": now.word, "say": now.say])
            }
        }
        panel.word(Field("Written", word.word) { now.word = $0; save() }, Field("Said as", word.say) { now.say = $0; save() },
                   Button("Remove", .plain) { [self] in
                       if word.word.isEmpty { adding = false; build() } else { Core.run("forget", ["word": word.word]) }
                   })
    }
}

/// Knows the usual keys itself. An Edit menu would do the same, but macOS adds
/// its writing tools to one, and with them 640 libraries and 40 MB of memory.
final class Window: NSWindow {
    private static let keys: [String: Selector] = [
        "x": #selector(NSText.cut), "c": #selector(NSText.copy(_:)), "v": #selector(NSText.paste), "a": #selector(NSText.selectAll),
        "z": Selector(("undo:")), "Z": Selector(("redo:")), "w": #selector(performClose), "q": #selector(NSApplication.terminate),
    ]

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let command = event.modifierFlags.intersection([.command, .option, .control]) == .command
        if command, let act = Self.keys[event.charactersIgnoringModifiers ?? ""], NSApp.sendAction(act, to: nil, from: self) { return true }
        return super.performKeyEquivalent(with: event)
    }

    override func cancelOperation(_ sender: Any?) {}
}

func speedText(_ speed: Double) -> String {
    let text = String(format: "%.2f", speed)
    return (text.hasSuffix("0") ? String(text.dropLast()) : text) + "×"
}

final class Dot: Press {
    private let isOn: Bool

    init(_ name: String, isOn: Bool, act: @escaping () -> Void) {
        self.isOn = isOn
        super.init(name, act: act)
        setAccessibilitySelected(isOn)
    }

    required init?(coder: NSCoder) { nil }
    override func draw(_ dirty: NSRect) {
        bounds.insetBy(dx: 4, dy: 8).fill(isOn ? Sakura.pink : Sakura.edge.withAlphaComponent(hovered ? 0.8 : 0.45), round: 4)
    }
}

final class Segments: Flipped {
    init(_ choices: [Choice]) {
        super.init(frame: .zero)
        var x: CGFloat = 3
        for choice in choices {
            let wide = choice.name.width(14) + 26
            put(choice, x, 3, wide, 28)
            x += wide
        }
        frame.size = CGSize(width: x + 3, height: 34)
    }

    required init?(coder: NSCoder) { nil }
    override func draw(_ dirty: NSRect) { bounds.fill(Sakura.control, round: 9) }
}

extension NSView {
    var everything: [NSView] { subviews.flatMap { [$0] + $0.everything } }
    func find(_ name: String) -> Press? { everything.lazy.compactMap { $0 as? Press }.first { $0.name.caseInsensitiveCompare(name) == .orderedSame } }
    func redraw() { needsDisplay = true; everything.forEach { $0.needsDisplay = true } }
}
