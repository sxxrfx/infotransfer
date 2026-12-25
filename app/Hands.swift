import AppKit
import Carbon.HIToolbox

/// Keys that work in every app, but only while they mean something.
enum HotKeys {
    private static var live: [UInt32: (EventHotKeyRef, () -> Void)] = [:]
    private static var ready = false

    /// Replaces the keys that are taken now. The number is the key's place on the keyboard.
    static func set(_ keys: [(code: Int, option: Bool, act: () -> Void)]) {
        let wanted = Set(keys.map { UInt32($0.code) })
        for (code, key) in live where !wanted.contains(code) {
            UnregisterEventHotKey(key.0)
            live[code] = nil
        }
        if !ready, !keys.isEmpty {
            ready = true
            var kind = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
            InstallEventHandler(GetApplicationEventTarget(), { _, event, _ in
                var id = EventHotKeyID()
                GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil, MemoryLayout<EventHotKeyID>.size, nil, &id)
                HotKeys.live[id.id]?.1()
                return noErr
            }, 1, &kind, nil, nil)
        }
        for key in keys {
            let code = UInt32(key.code)
            if let old = live[code] { live[code] = (old.0, key.act); continue }
            var ref: EventHotKeyRef?
            RegisterEventHotKey(code, key.option ? UInt32(optionKey) : 0, EventHotKeyID(signature: 0x4954_5832, id: code), GetApplicationEventTarget(), 0, &ref)
            if let ref { live[code] = (ref, key.act) }
        }
    }
}

/// What the reading key does.
enum Hands {
    private enum Seen { case waiting, text(Found), nothing, refused(Refusal) }

    private static var monitors: [Any] = []
    private static var follow: Any?
    private static var request: UInt64 = 0
    private static var held = false, released = false
    private static var seen = Seen.waiting
    private static var pointing = false
    private static var app: pid_t = 0
    /// The sections with numbers on them now.
    private(set) static var sections: [Found] = []
    /// What is being read, and where its letters are.
    private(set) static var reading: Found?

    /// Looks at the keyboard again; needed after the user gives permission.
    static func watch() {
        monitors.forEach(NSEvent.removeMonitor)
        guard !App.unseen else { return }
        let look: (NSEvent) -> Void = { event in
            if event.type == .flagsChanged { changed(event) } else if held { cancel() }
        }
        monitors = [NSEvent.addGlobalMonitorForEvents(matching: [.flagsChanged, .keyDown], handler: look),
                    NSEvent.addLocalMonitorForEvents(matching: [.flagsChanged, .keyDown]) { look($0); return $0 }].compactMap { $0 }
    }

    private static func changed(_ event: NSEvent) {
        let fn = Core.state.settings.key == "fn", mine = event.keyCode == (fn ? kVK_Function : kVK_RightOption)
        guard mine else { return held ? cancel() : () }
        let flags = event.modifierFlags.intersection([.shift, .control, .option, .command, .function])
        if flags.isEmpty { up() } else if flags == (fn ? .function : .option) { down() } else { cancel() }
    }

    /// Nothing waits for a choice any more, and nothing on its way may start.
    static func cancel() {
        request = it_begin()
        (held, released, pointing, sections, seen) = (false, false, false, [], .waiting)
        follow.map(NSEvent.removeMonitor)
        follow = nil
        if Marks.shared.kind != .word { Marks.shared.clear() }
        Stage.refresh()
    }

    static var isBusy: Bool { held || released || !sections.isEmpty || Marks.shared.kind == .box }

    // MARK: Down and up

    static func down() {
        guard !held else { return }
        let choosing = isBusy
        cancel()
        // A second tap while choosing means never mind.
        if choosing { return }
        held = true
        app = NSApp.isActive ? getpid() : NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0
        let (number, app) = (request, app)
        Eyes.queue.async {
            var result = Seen.nothing
            do { if let found = try Eyes.selection(in: app) { result = .text(found) } } catch { result = .refused(error as? Refusal ?? .nothing) }
            DispatchQueue.main.async { if number == request { arrived(result) } }
        }
        Stage.refresh()
    }

    static func up() {
        guard held else { return }
        (held, released) = (false, true)
        act()
    }

    private static func arrived(_ result: Seen) {
        seen = result
        switch result {
        case .text(let found): it_prepare(found.text)
        case .nothing where !Core.state.busy && Core.state.settings.mode == "point" && app != getpid():
            pointing = true
            seen = .waiting
            point()
            if !released { follow = NSEvent.addGlobalMonitorForEvents(matching: .mouseMoved) { _ in point() } }
        default: break
        }
        act()
    }

    private static var asking = false

    /// Outlines the paragraph under the pointer for as long as the key is held.
    private static func point() {
        guard pointing, !asking else { return }
        asking = true
        let number = request, place = Eyes.flip(CGRect(origin: NSEvent.mouseLocation, size: .zero)).origin, on = Core.state.settings.carryOn
        Eyes.queue.async {
            var result = Seen.nothing
            do { if let found = try pointed(place, on) { result = .text(found) } } catch { result = .refused(error as? Refusal ?? .nothing) }
            DispatchQueue.main.async {
                asking = false
                guard number == request, pointing else { return }
                seen = result
                if case .text(let found) = result {
                    it_prepare(found.text)
                    if !released, !found.frame.isNull { Marks.shared.ring(found.frame) }
                } else {
                    Marks.shared.clear()
                }
                act()
            }
        }
    }

    /// The paragraph at a place: from the app if it says, otherwise from the picture.
    static func pointed(_ place: CGPoint, _ on: Bool) throws -> Found? {
        if let found = try Eyes.block(at: place, andOn: on) { return found }
        guard Sight.allowed else { return nil }
        let around = CGRect(x: place.x - 450, y: place.y - 260, width: 900, height: 520)
        let main = CGDisplayBounds(CGMainDisplayID())
        let blocks = try Sight.read(main.contains(place) ? around.intersection(main) : around)
        guard let i = blocks.firstIndex(where: { $0.frame.insetBy(dx: -8, dy: -8).contains(place) }) else { return nil }
        return Found.join(Array(blocks[i...(on ? blocks.count - 1 : i)]))
    }

    /// Acts once the key is up and it is known what there is to read.
    private static func act() {
        guard released else { return }
        switch seen {
        case .waiting: return
        case .text(let found): finish { read(found) }
        case .refused(let refusal): finish { tell(refusal) }
        case .nothing:
            if Core.state.busy { return finish { Core.run("toggle") } }
            if app == getpid() { return finish { if Windows.shared.practice != nil { Core.run("tell", ["text": "Select the sentence first."]) } } }
            switch Core.state.settings.mode {
            case "pick": number()
            case "area": finish { box() }
            default: finish { tell(.nothing) }
            }
        }
    }

    private static func finish(_ then: () -> Void) {
        let number = request
        (released, pointing, seen) = (false, false, .waiting)
        follow.map(NSEvent.removeMonitor)
        follow = nil
        if Marks.shared.kind == .ring { Marks.shared.clear() }
        request = number
        then()
        Stage.refresh()
    }

    static func tell(_ refusal: Refusal) { Core.run("tell", ["text": refusal.notice]) }

    /// Reads what was found, unless something newer began meanwhile.
    static func read(_ found: Found, tap: Bool = true) {
        if Core.state.text != found.text { reading = found }
        Core.run("read", ["text": found.text, "tap": tap, "request": request])
    }

    // MARK: Numbers and the box

    static func list(in app: pid_t) throws -> [Found] {
        let found = try Eyes.numbered(in: app, andOn: Core.state.settings.carryOn)
        if !found.isEmpty { return found }
        guard let window = Eyes.windowFrame(of: app), Sight.allowed else { return [] }
        return Array(try Sight.read(window).filter { $0.text.count > 11 }.prefix(9))
    }

    private static func number() {
        let (number, app) = (request, app)
        seen = .waiting
        Eyes.queue.async {
            let result = Result { try list(in: app) }
            DispatchQueue.main.async {
                guard number == request else { return }
                finish {
                    switch result {
                    case .success(let found) where found.isEmpty: tell(.nothing)
                    case .success(let found): offer(found)
                    case .failure(let error): tell(error as? Refusal ?? .nothing)
                    }
                }
            }
        }
    }

    static func offer(_ found: [Found]) {
        sections = found
        Marks.shared.numbers(found.map(\.frame)) { i in i.map { choose($0) } ?? cancel() }
        let number = request
        after(15) { if number == request, !sections.isEmpty { cancel() } }
        Stage.refresh()
    }

    static func choose(_ i: Int) {
        guard sections.indices.contains(i) else { return }
        let found = sections[i]
        sections = []
        Marks.shared.clear()
        read(found, tap: false)
    }

    private static func box() {
        guard Sight.allowed else { return tell(.screen) }
        Marks.shared.box { rect in
            guard let rect else { return cancel() }
            let number = request
            Eyes.queue.async {
                let result = Result { try see(rect) }
                DispatchQueue.main.async {
                    guard number == request else { return }
                    switch result {
                    case .success(let found): read(found, tap: false)
                    case .failure(let error): tell(error as? Refusal ?? .nothing)
                    }
                }
            }
        }
        let number = request
        after(20) { if number == request, Marks.shared.kind == .box { cancel() } }
    }

    static func see(_ rect: CGRect) throws -> Found {
        guard let found = Found.join(try Sight.read(rect)) else { throw Refusal(notice: "There is no text in that box.") }
        return found
    }

    static func clipboard() {
        let board = NSPasteboard.general, hidden = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"].map { NSPasteboard.PasteboardType($0) }
        if board.availableType(from: hidden) != nil { return tell(.password) }
        guard let text = board.string(forType: .string), !text.blank else { return Core.run("tell", ["text": "Nothing readable has been copied."]).void }
        request = it_begin()
        read(Found(text: text))
    }
}

extension Dictionary { var void: Void { () } }

/// Keeps the caption, the marks and the keys in step with what is being heard.
enum Stage {
    private static var timer: Timer?
    private static var line: (range: NSRange, words: [NSRange]) = (NSRange(), [])
    private static var letters: NSString = ""
    private static var note = "", notice = 0, speed = 0.0
    private static var asking = false, shown = NSRange()
    /// Whether the last word was also marked in the app it came from.
    private(set) static var inPlace = false

    static func refresh() {
        let before = Core.state
        Core.look()
        let state = Core.state
        if state.settings.speed != speed, speed > 0, state.busy {
            (note, notice) = (speedText(state.settings.speed), notice + 1)
            let number = notice
            after(1.2) { if number == notice { note = ""; show() } }
        }
        speed = state.settings.speed
        if state.text != before.text {
            (letters, line, shown) = ((state.text ?? "") as NSString, (NSRange(), []), NSRange())
            Marks.shared.clearWord()
        }
        if before.voiceInMemory, !state.voiceInMemory { App.tidy() }
        if state.notice != before.notice, state.notice != nil { after(6.1) { refresh() } }

        let moving = state.status == "starting" || state.status == "reading"
        if moving, timer == nil {
            timer = Timer(timeInterval: 1 / 30, repeats: true) { _ in show() }
            timer.map { RunLoop.main.add($0, forMode: .common) }
        } else if !moving {
            timer?.invalidate()
            timer = nil
        }

        var keys: [(code: Int, option: Bool, act: () -> Void)] = []
        if state.busy || Hands.isBusy || state.notice != nil { keys.append((kVK_Escape, false, { Core.run("stop") })) }
        if state.busy {
            keys += [(kVK_UpArrow, true, { Hands.cancel(); Core.run("faster") }), (kVK_DownArrow, true, { Hands.cancel(); Core.run("slower") })]
        }
        let digits = [kVK_ANSI_1, kVK_ANSI_2, kVK_ANSI_3, kVK_ANSI_4, kVK_ANSI_5, kVK_ANSI_6, kVK_ANSI_7, kVK_ANSI_8, kVK_ANSI_9]
        keys += digits.prefix(Hands.sections.count).enumerated().map { i, code in (code, false, { Hands.choose(i) }) }
        if !App.unseen { HotKeys.set(keys) }

        show()
        App.icon()
        Windows.shared.refresh()
    }

    private static func show() {
        let state = Core.state, look = it_look()
        // A notice comes first: it says why something else is not happening.
        if let notice = state.notice {
            Marks.shared.clearWord()
            let ask: (() -> Void)? = notice == Refusal.text.notice ? Eyes.ask : notice == Refusal.screen.notice ? Sight.ask : nil
            return Caption.shared.show(.notice(notice, button: ask == nil ? nil : "Open the list")) { ask?() }
        }
        if !Hands.sections.isEmpty { return Caption.shared.show(.notice("Press a number, or Esc", button: nil)) }
        if Marks.shared.kind == .box { return Caption.shared.show(.notice("Drag a box around the text", button: nil)) }
        guard look.status != 0, look.to > look.from, Int(look.to) <= letters.length else {
            if look.status == 0 { Marks.shared.clearWord() }
            // Between two texts there is nothing to show; before the first word, too.
            return look.status == 0 || shown.length == 0 ? Caption.shared.show(.nothing) : ()
        }
        let word = NSRange(location: Int(look.from), length: Int(look.to - look.from))
        if !NSLocationInRange(word.location, line.range) { line = findLine(word.location) }
        let now = line.words.lastIndex { $0.location <= word.location } ?? 0
        Caption.shared.show(.words(line: line.words.map { letters.substring(with: $0) }, now: now, note: look.status == 3 ? "Paused" : note))
        mark(word)
    }

    /// The caption's line: up to eight words of the paragraph, and not too wide.
    private static func findLine(_ at: Int) -> (NSRange, [NSRange]) {
        let paragraph = letters.paragraphRange(for: NSRange(location: at, length: 0)), space = CharacterSet.whitespacesAndNewlines
        var words: [NSRange] = [], width = 0, place = paragraph.location
        while place < NSMaxRange(paragraph) {
            let gap = letters.rangeOfCharacter(from: space, range: NSRange(location: place, length: NSMaxRange(paragraph) - place))
            let end = gap.length == 0 ? NSMaxRange(paragraph) : gap.location
            if end > place {
                // A web address can be longer than the screen is wide.
                let word = NSRange(location: place, length: min(end - place, 60))
                if words.count == 8 || (width + word.length > 70 && !words.isEmpty) {
                    if place > at { break }
                    (words, width) = ([], 0)
                }
                words.append(word)
                width += word.length + 1
            }
            place = max(end, place) + max(1, gap.length == 0 ? 1 : gap.length)
        }
        guard let first = words.first?.location else { return (NSRange(location: at, length: 1), [NSRange(location: at, length: 1)]) }
        return (NSRange(location: first, length: max(place, at + 1) - first), words)
    }

    /// Marks the word in the app it came from, if that app is in front and says where it is.
    private static func mark(_ word: NSRange) {
        guard let found = Hands.reading, found.text == Core.state.text, !asking, word != shown || Int(CACurrentMediaTime() * 30) % 5 == 0 else { return }
        (asking, shown) = (true, word)
        Eyes.queue.async {
            var place = found.spot(word)
            if let spot = place, found.app != 0, !Eyes.isShowing(found.app, at: CGPoint(x: spot.midX, y: spot.midY)) { place = nil }
            DispatchQueue.main.async {
                asking = false
                guard Core.state.busy, found.text == Core.state.text, Core.state.notice == nil, !Hands.isBusy else { return }
                inPlace = place != nil
                if let place { Marks.shared.word(place) } else { Marks.shared.clearWord() }
            }
        }
    }
}

extension Marks {
    func clearWord() { if kind == .word { clear() } }
}
