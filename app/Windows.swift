import AppKit

/// The two windows. Each is built when opened and gone when closed.
final class Windows: NSObject, NSWindowDelegate {
    static let shared = Windows()
    private(set) var window: NSWindow?
    private(set) var name: String?
    private(set) var step = 0
    /// The setting whose control is shown under the sentence.
    private var part = "key"
    /// The sentence to try the key on, while it is shown.
    private(set) weak var practice: NSTextView?
    private weak var sentence: Sentence?
    private var film: Film?
    private var result: Result?
    /// The steps that have been shown, and how the practice went.
    private var seen: Set<Int> = []
    private(set) var practised: Core.Practised?
    private var built = ""
    /// A word that is being taught, and the one that was removed last.
    private var teaching: Core.Word?, gone: Core.Word?

    private var settings: Core.Settings { Core.state.settings }
    private static let steps = 3

    func open(_ name: String, step: Int = 0) {
        if self.name != name { close() }
        self.step = min(Self.steps - 1, max(0, step))
        self.name = name
        Core.run("window", ["name": name])
        if name == "settings", Core.state.login == nil { Core.run("login") }
        if window == nil {
            let screen = App.screen ?? (NSScreen.main ?? NSScreen.screens[0]).visibleFrame.size
            let wide = min(1400, max(900, screen.width * 0.76))
            // On an upright screen the text needs its width more than the picture its height.
            let size = name == "welcome" ? CGSize(width: wide, height: min(900, wide / 1.45, max(600, screen.height * 0.78))) : CGSize(width: 660, height: 540)
            let window = Window(contentRect: CGRect(origin: .zero, size: size), styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: false)
            window.title = name == "welcome" ? "Welcome to InfoTransfer" : "InfoTransfer Settings"
            (window.titleVisibility, window.titlebarAppearsTransparent, window.isReleasedWhenClosed) = (.hidden, true, false)
            (window.titlebarSeparatorStyle, window.isMovableByWindowBackground) = (.none, true)
            if name == "welcome" {
                // An empty toolbar puts the window's own buttons on the picture instead of across its corner.
                let toolbar = NSToolbar()
                if #available(macOS 15, *) { toolbar.allowsDisplayModeCustomization = false }
                (window.toolbar, window.toolbarStyle) = (toolbar, .unified)
            }
            // For the colours of the screen itself macOS takes twice the memory.
            (window.backgroundColor, window.colorSpace) = (Paint.back, .sRGB)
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

    /// Opens the settings on a word that Heart should say differently.
    func teach(_ word: String) {
        Core.run("stop")
        finishTyping()
        teaching = settings.ownWords.contains { $0.word == word } ? nil : Core.Word(word: word, say: "")
        part = "words"
        open("settings")
        window?.makeFirstResponder(teaching == nil ? fields.last { $0.word == word } : fields.last)
    }

    func quit() {
        finishTyping()
        Core.run("quit")
    }

    private var fields: [Field] { window?.contentView?.everything.compactMap { $0 as? Field } ?? [] }
    private var typing: Field? { fields.first { $0.currentEditor() != nil } }

    /// Saves what was typed, as leaving the field does.
    private func finishTyping() { if typing != nil { window?.makeFirstResponder(nil) } }

    func windowWillClose(_ notification: Notification) {
        if name == "welcome", !settings.welcomed { Core.run("set", ["welcomed": true]) }
        window?.makeFirstResponder(nil)
        window?.contentView = nil
        (window, name, film, result, practised, built, teaching, gone, part) = (nil, nil, nil, nil, nil, "", nil, nil, "key")
        seen = []
        Core.run("window", ["name": NSNull()])
    }

    /// Draws again after a change; builds again only when there is something else to show.
    func refresh() {
        guard let window else { return }
        if name == "welcome", let new = Core.state.practised { practised = new }
        guard built == shape else { return build() }
        sentence?.show(name == "welcome" ? main : main + more, open: part)
        window.contentView?.redraw()
    }

    /// Says which controls the window has now.
    private var shape: String {
        // Only the sample button changes while reading; the practice sentence must keep its selection.
        let busy = Core.state.busy && (name == "settings" || step == 1)
        return "\(name ?? "") \(step) \(part) \(Core.state.maySeeText) \(busy) \(settings.ownWords) \(String(describing: teaching)) \(gone?.word ?? "")" + (name == "welcome" ? "\(settings.key) \(String(describing: practised))" : "")
    }

    private func build() {
        guard let content = window?.contentView as? Flipped else { return }
        built = shape
        let focused = window?.firstResponder as? Press, typing = typing, editor = typing?.currentEditor()
        let typed = editor?.string ?? "", chosen = editor?.selectedRange ?? NSRange()
        typing?.delegate = nil
        content.subviews.filter { $0 !== film && $0 !== result }.forEach { $0.removeFromSuperview() }
        name == "welcome" ? welcome(content) : preferences(content)
        content.redraw()
        if let focused, let view = content.find(focused.name) { window?.makeFirstResponder(view) }
        // Someone who is typing goes on in the new field.
        if let typing, let field = fields.first(where: { $0.word == typing.word && $0.placeholderString == typing.placeholderString }) {
            field.stringValue = typed
            window?.makeFirstResponder(field)
            field.currentEditor()?.selectedRange = chosen
        }
    }

    /// The practice sentence and the place of each word: what is selected of it, or all.
    func trial() -> [String: Any] {
        guard let view = practice, view.window != nil else { return [:] }
        let text = view.string as NSString, all = NSRange(location: 0, length: text.length), chosen = view.selectedRange().length > 0 ? view.selectedRange() : all
        func place(_ range: NSRange) -> [[CGFloat]] {
            let box = flip(view.firstRect(forCharacterRange: range, actualRange: nil))
            return [[box.minX, box.minY], [box.width, box.height]]
        }
        var words: [[String: Any]] = []
        text.enumerateSubstrings(in: chosen, options: .byWords) { _, range, _, _ in
            words.append(["from": range.location - chosen.location, "length": range.length, "place": place(range)])
        }
        return ["whole": chosen == all, "sentence": ["text": text.substring(with: chosen), "frame": place(chosen), "words": words]]
    }

    // MARK: The sentence

    private var main: [Sentence.Piece] {
        let wait = String(format: "%.1f", settings.silence)
        return [.plain("When I tap "), .word(settings.key == "fn" ? "Fn" : "right Option", part: "key", name: "Reading key"),
                .plain(", read the "), .word(settings.begin, part: "begin", name: "How much to read"),
                .plain(" I point at, at "), .word(speedText(settings.speed), part: "speed", name: "Reading speed"),
                .plain(" speed, and wait "), .word(wait == "1.0" ? "1 second" : "\(wait) seconds", part: "silence", name: "Wait"),
                .plain(" between paragraphs.")]
    }

    private var more: [Sentence.Piece] {
        let count = settings.ownWords.count
        return [.plain(" Make the sound "), .word(settings.softer ? "softer" : "as it is", part: "softer", name: "Sound"),
                .plain(". Say "), .word("\(count) word\(count == 1 ? "" : "s")", part: "words", name: "My words"),
                .plain(" my way. "), .word(opensAtLogin ? "Open" : "Don’t open", part: "login", name: "At login"),
                .plain(" when I log in. Show the menu bar picture "), .word(settings.menuBar ? "always" : "while reading", part: "menu", name: "Menu bar"),
                .plain(". InfoTransfer "), .word(Core.state.maySeeText ? "can" : "cannot", part: "access", name: "Permission"),
                .plain(" see text in other apps.")]
    }

    private var opensAtLogin: Bool { Core.state.login == true }

    private func say(_ pieces: [Sentence.Piece], _ size: CGFloat, _ width: CGFloat) -> Sentence {
        let view = Sentence(size, width: width) { [self] in
            finishTyping()
            part = $0
            build()
        }
        view.show(pieces, open: part)
        sentence = view
        return view
    }

    /// The control for the word that is open.
    private func control(_ width: CGFloat) -> Panel {
        let panel = Panel(width: width)
        func choices(_ title: String, _ setting: String, _ now: @escaping () -> String, _ all: [(String, String)]) {
            let row = Segments(all.map { value, name in
                Choice(name, .segment, isOn: { now() == value }) { [self] in
                    Core.run("set", [setting: value])
                    film?.play(2)
                }
            })
            panel.row(title, row, row.frame.size)
        }
        func sample() {
            let playing = Core.state.busy
            panel.row(Button(playing ? "Stop the sample" : "Hear a sample", .link) { Core.run(playing ? "stop" : "sample") })
        }
        switch part {
        case "begin":
            choices("Start with", "begin", { Core.state.settings.begin }, [("sentence", "Sentence"), ("paragraph", "Paragraph"), ("section", "Section"), ("page", "Page")])
        case "speed":
            panel.slider(Slider("Speed", 0.75...2, notch: 0.05, value: { Core.state.settings.speed }, show: speedText) { Core.run("set", ["speed": $0]) })
            sample()
        case "silence":
            panel.slider(Slider("Silence between paragraphs", 0...2, notch: 0.1, value: { Core.state.settings.silence }, show: { String(format: "%.1f s", $0) }) { Core.run("set", ["silence": $0]) })
            sample()
        case "softer":
            panel.row("Softer sound", Switch("Softer sound", isOn: { Core.state.settings.softer }) { Core.run("set", ["softer": !Core.state.settings.softer]) }, Self.switchSize)
            sample()
        case "words":
            for word in settings.ownWords { row(panel, word) }
            if let teaching { row(panel, teaching, isNew: true) }
            if settings.ownWords.isEmpty, teaching == nil { panel.row("Add a word that Heart gets wrong.", soft: true) }
            let add = Button("Add a word", .link) { [self] in
                finishTyping()
                (teaching, gone) = (Core.Word(word: "", say: ""), nil)
                build()
                window?.makeFirstResponder(fields.suffix(2).first)
            }
            let back = gone.map { word in
                Button("Put \(word.word) back", .link) { [self] in
                    gone = nil
                    Core.run("say-as", ["word": word.word, "say": word.say])
                }
            }
            panel.row(add, back)
        case "login":
            panel.row("Open when I log in", Switch("Open when I log in", isOn: { Core.state.login == true }) { [self] in Core.run("login", ["on": !opensAtLogin]) }, Self.switchSize)
        case "menu":
            panel.row("Always show in the menu bar", Switch("Always show in the menu bar", isOn: { Core.state.settings.menuBar }) { Core.run("set", ["menu_bar": !Core.state.settings.menuBar]) }, Self.switchSize)
            panel.row("Uses about 20 MB of memory. Or open InfoTransfer again to come here.", soft: true)
        case "access":
            let button = Button(Core.state.maySeeText ? "Allowed" : "Open the list", .second) { Core.run("allow", ["what": "text"]) }
            panel.row("Selected text in other apps", button, CGSize(width: button.room, height: 34))
            let screen = Button(Core.state.maySeeScreen ? "Allowed" : "Open the screen list", .second) { Core.run("allow", ["what": "screen"]) }
            panel.row("Text in pictures", screen, CGSize(width: screen.room, height: 34))
        default:
            choices("Key", "key", { Core.state.settings.key }, [("option", "Right ⌥"), ("fn", "Fn")])
        }
        return panel
    }

    private static let switchSize = CGSize(width: 42, height: 25)

    private func row(_ panel: Panel, _ word: Core.Word, isNew: Bool = false) {
        let place = isNew ? "" : word.word
        func save(_ part: WritableKeyPath<Core.Word, String>, _ text: String) {
            var now = isNew ? teaching ?? word : word
            now[keyPath: part] = text.trimmingCharacters(in: .whitespacesAndNewlines)
            guard now != word else { return }
            if isNew { teaching = now }
            guard !now.word.isEmpty, !now.say.isEmpty else { return }
            if isNew { teaching = nil }
            fields.filter { $0.word == place }.forEach { $0.word = now.word }
            Core.run("say-as", ["word": now.word, "say": now.say, "instead": word.word])
        }
        panel.word(Field("Written", word.word, of: place) { save(\.word, $0) }, Field("Said as", word.say, of: place) { save(\.say, $0) },
                   Button("Remove", .plain) { [self] in
                       if let typing, typing.word == place {
                           typing.delegate = nil
                           window?.makeFirstResponder(nil)
                       }
                       guard isNew else {
                           gone = word
                           return Core.run("forget", ["word": word.word])
                       }
                       teaching = nil
                       build()
                   })
    }

    // MARK: Welcome

    private func go(to step: Int) {
        guard step < Self.steps else { return close() }
        (self.step, part) = (step, "key")
        if Core.state.busy { Core.run("stop") }
        build()
    }

    /// The moving picture, or how the practice went once it is over.
    private func picture(_ content: Flipped, _ box: CGRect) {
        let scene = step == 1 ? ["key", "begin"].first { $0 == part } ?? "pace" : "grow"
        if let film {
            if film.accessibilityIdentifier() != scene { film.scene = .named(scene) }
        } else {
            let film = Film(.named(scene))
            content.put(film, box.minX, box.minY, box.width, box.height)
            self.film = film
        }
        film?.setAccessibilityIdentifier(scene)

        guard step == 2, let practised, result?.story != practised else {
            if step != 2, let result { result.removeFromSuperview(); self.result = nil; film?.isHidden = false }
            return
        }
        let new = Result(practised), old = result
        content.put(new, box.minX, box.minY, box.width, box.height)
        film?.isHidden = false
        new.enter { [weak self] in self?.film?.isHidden = true }
        result = new
        old?.removeFromSuperview()
    }

    private func welcome(_ content: Flipped) {
        let size = content.bounds.size, stage = (size.width * 0.51).rounded(), wide = size.width - stage - 96, x = stage + 48
        let key = settings.key == "fn" ? "Fn" : "right Option", isNew = seen.insert(step).inserted
        picture(content, CGRect(x: 8, y: 8, width: stage - 8, height: size.height - 16))

        var y: CGFloat = 72, late = 0.0
        /// The parts rise one after the other, the first time a step is seen.
        func add(_ view: NSView, _ height: CGFloat, gap: CGFloat = 0) {
            content.put(isNew ? Mask(view) : view, x, y, wide, height)
            if isNew {
                view.frame.size = CGSize(width: wide, height: height)
                Motion.rise(view, by: height, after: late)
            }
            y += height + gap
            late += 0.06
        }
        func words(_ text: String, _ color: NSColor = Paint.soft, gap: CGFloat = 0) {
            let view = label(text, 15, .regular, color)
            add(view, ceil(view.sizeThatFits(CGSize(width: wide, height: 400)).height), gap: gap)
        }
        func title(_ text: String) {
            let view = headline(text, CGSize(width: wide, height: 210))
            add(view, ceil(view.sizeThatFits(CGSize(width: wide, height: 400)).height), gap: 18)
        }

        switch step {
        case 0:
            title("Tap one key to listen")
            words("Heart starts at once with the words you selected, or the text you point at. Nothing leaves this Mac.", gap: 28)
            let panel = Panel(width: wide), text = wide - 40
            let head = label(Core.state.maySeeText ? "InfoTransfer can see what you select" : "First, let it see what you select", 15, .semibold)
            let body = label(Core.state.maySeeText ? "You can turn this off again in System Settings." : "macOS asks you to allow this. Turn on InfoTransfer in the list that opens.", 15, .regular, Paint.soft)
            let tall = ceil(body.sizeThatFits(CGSize(width: text, height: 200)).height)
            panel.put(head, 20, 18, text, 20)
            panel.put(body, 20, 42, text, tall)
            if !Core.state.maySeeText {
                let button = Button("Open the list", .second) { Core.run("allow", ["what": "text"]) }
                panel.put(button, 20, 56 + tall, button.room, 38)
            }
            add(panel, tall + (Core.state.maySeeText ? 60 : 112))
        case 1:
            // The largest control fits below, so that the sentence stays as large as it is.
            let view = say(main, Sentence.largest(main, in: CGSize(width: wide, height: 330), 40), wide)
            add(view, view.frame.height, gap: 20)
            let panel = control(wide)
            add(panel, panel.height, gap: 18)
            words("Change any underlined word. You can come back to this at any time.")
        default:
            title("Try it here")
            words("Point at this sentence and tap \(key). Then hold the key and press ← for one word.", gap: 28)
            let panel = Panel(width: wide), text = NSTextView(frame: CGRect(x: 0, y: 0, width: wide - 48, height: 10))
            text.string = "The first warm week of spring brings the cherry trees into flower, all at once."
            (text.isEditable, text.drawsBackground, text.font, text.textColor) = (false, false, .systemFont(ofSize: 26, weight: .semibold), Paint.ink)
            text.textContainer?.lineFragmentPadding = 0
            text.selectedTextAttributes = [.backgroundColor: Paint.pick]
            text.setAccessibilityLabel("A sentence to try")
            text.sizeToFit()
            panel.put(text, 24, 20, wide - 48, text.frame.height)
            practice = text
            add(panel, text.frame.height + 40, gap: 18)
            words("Open InfoTransfer again to change anything.")
        }

        let foot = size.height - 32 - 42
        let next = Button(step < Self.steps - 1 ? "Continue" : "Done", .go) { [self] in go(to: step + 1) }
        content.put(next, x + wide - next.room, foot, next.room, 42)
        if step > 0 {
            let back = Button("Back", .plain) { [self] in go(to: step - 1) }
            content.put(back, x + wide - next.room - back.room - 4, foot, back.room, 42)
        }
        var dot = x - 4
        for i in 0..<Self.steps {
            let wide: CGFloat = i == step ? 30 : 16
            content.put(Dot("Step \(i + 1)", isOn: i == step) { [self] in go(to: i) }, dot, foot + 9, wide, 24)
            dot += wide + 2
        }
    }

    // MARK: Settings

    private func preferences(_ content: Flipped) {
        let size = content.bounds.size, wide = size.width - 88, foot = size.height - 22 - 36
        let view = say(main + more, 26, wide)
        content.put(view, 44, 46, wide, view.frame.height)

        // A long list of words scrolls; everything else fits.
        let panel = control(wide), top = 46 + view.frame.height + 16, tall = min(panel.height, foot - 14 - top)
        panel.frame.size.height = panel.height
        if tall < panel.height {
            let scroll = NSScrollView()
            (scroll.drawsBackground, scroll.hasVerticalScroller, scroll.documentView) = (false, true, panel)
            content.put(scroll, 44, top, wide, tall)
            panel.scroll(CGPoint(x: 0, y: panel.height))
        } else {
            content.put(panel, 44, top, wide, tall)
        }

        let copied = Button("Read what I copied", .link) { Core.run("read-clipboard") }
        content.put(copied, 44, foot, copied.room, 36)
        let quit = Button("Quit", .plain) { [self] in quit() }, first = Button("First launch", .plain) { [self] in open("welcome") }
        content.put(quit, size.width - 32 - quit.room, foot, quit.room, 36)
        content.put(first, size.width - 32 - quit.room - first.room, foot, first.room, 36)
    }
}

/// Knows the usual keys itself. An Edit menu would do the same, but macOS adds
/// its writing tools to one, and with them 640 libraries and 40 MB of memory.
final class Window: NSWindow {
    private static let keys: [String: Selector] = [
        "x": #selector(NSText.cut), "c": #selector(NSText.copy(_:)), "v": #selector(NSText.paste), "a": #selector(NSText.selectAll),
        "z": Selector(("undo:")), "Z": Selector(("redo:")), "w": #selector(performClose), "q": #selector(quit),
    ]

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let command = event.modifierFlags.intersection([.command, .option, .control]) == .command
        if command, let act = Self.keys[event.charactersIgnoringModifiers ?? ""], NSApp.sendAction(act, to: nil, from: self) { return true }
        return super.performKeyEquivalent(with: event)
    }

    override func cancelOperation(_ sender: Any?) {}
    @objc private func quit() { Windows.shared.quit() }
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
        bounds.insetBy(dx: 4, dy: 8).fill(isOn ? Paint.accent : hovered ? Paint.edge : Paint.rim, round: 4)
    }
}

extension NSView {
    var everything: [NSView] { subviews.flatMap { [$0] + $0.everything } }
    func find(_ name: String) -> Press? { everything.lazy.compactMap { $0 as? Press }.first { $0.name.caseInsensitiveCompare(name) == .orderedSame } }
    var controls: [String] { everything.compactMap { ($0 as? Press)?.name } }
    func redraw() { needsDisplay = true; everything.forEach { $0.needsDisplay = true } }
}
