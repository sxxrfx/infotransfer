import AppKit
import Carbon.HIToolbox

/// Keys that work in every app, but only while they mean something.
enum HotKeys {
    private static var live: [UInt32: (EventHotKeyRef, () -> Void)] = [:]
    private static var ready = false

    /// Replaces the keys that are taken now. The number is the key's place on the keyboard.
    static func set(_ keys: [(code: Int, with: Int, act: () -> Void)]) {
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
            RegisterEventHotKey(code, UInt32(key.with), EventHotKeyID(signature: 0x4954_5832, id: code), GetApplicationEventTarget(), 0, &ref)
            if let ref { live[code] = (ref, key.act) }
        }
    }
}

/// What the reading key does: a tap reads, and holding it opens the rest.
enum Hands {
    private enum Seen { case waiting, text(Found), nothing, refused(Refusal) }

    private static let pages = DispatchQueue(label: "pages", qos: .userInitiated)
    private static var monitors: [Any] = []
    private static var request: UInt64 = 0
    private static var held = false, released = false, used = false, since = 0.0, letGo = 0.0
    private static var seen = Seen.waiting
    private static var app: pid_t = 0
    /// The key is held long enough to show what else it can do.
    private(set) static var isHolding = false
    /// A picture is being read, which takes a moment.
    private(set) static var isLooking = false
    /// What is being read, and where its letters are.
    private(set) static var reading: Found?

    static var isBusy: Bool { held || released || isLooking }

    /// Looks at the keyboard again; needed after the user gives permission.
    static func watch() {
        monitors.forEach(NSEvent.removeMonitor)
        guard !App.unseen else { return }
        let look: (NSEvent) -> Void = { event in
            if event.type == .flagsChanged { changed(event) } else if held, !used { cancel() }
        }
        let events: NSEvent.EventTypeMask = [.flagsChanged, .keyDown, .leftMouseDown]
        monitors = [NSEvent.addGlobalMonitorForEvents(matching: events, handler: look),
                    NSEvent.addLocalMonitorForEvents(matching: [.flagsChanged, .keyDown]) { look($0); return $0 }].compactMap { $0 }
    }

    private static func changed(_ event: NSEvent) {
        let fn = Core.state.settings.key == "fn"
        guard event.keyCode == (fn ? kVK_Function : kVK_RightOption) else { return held ? cancel() : () }
        let flags = event.modifierFlags.intersection([.shift, .control, .option, .command, .function])
        if flags.isEmpty { up(at: event.timestamp) } else if flags == (fn ? .function : .option) { down() } else { cancel() }
    }

    /// Nothing on its way may start any more.
    static func cancel() {
        request = it_begin()
        (held, released, used, isHolding, isLooking, seen) = (false, false, false, false, false, .waiting)
        Veil.shared.hide()
        Stage.refresh()
    }

    // MARK: The key

    static func down(in other: pid_t? = nil) {
        guard !held else { return }
        cancel()
        (held, since) = (true, CACurrentMediaTime())
        app = other ?? (NSApp.isActive ? getpid() : NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0)
        let (number, app, size) = (request, app, Core.state.settings.begin)
        let place = Core.state.busy || app == getpid() || other != nil ? nil : pointer
        Eyes.queue.async {
            var result = Seen.nothing
            do { if let found = try find(in: app, or: place, size) { result = .text(found) } } catch { result = .refused(error as? Refusal ?? .nothing) }
            DispatchQueue.main.async {
                guard number == request, !used else { return }
                seen = result
                if case .text(let found) = result { Core.json(found.request(size)).withCString(it_prepare) }
                act()
            }
        }
        after(0.35) { if held, number == request { hold() } }
        Stage.refresh()
    }

    static func up(at time: TimeInterval = CACurrentMediaTime()) {
        guard held else { return }
        // A slow tap is still a tap; a long look at the hint is not.
        let tapped = !used && (!isHolding || time - since < 0.7)
        (held, isHolding) = (false, false)
        if Veil.shared.isDrawing { return Stage.refresh() }
        guard tapped else { return cancel() }
        Veil.shared.hide()
        (released, letGo) = (true, time)
        act()
        Stage.refresh()
    }

    private static func hold() {
        isHolding = true
        if !App.unseen { Veil.shared.show { box($0) } }
        Stage.refresh()
    }

    /// The arrow keys while the key is held.
    static func use(_ command: String) {
        if held { (used, isHolding, seen) = (true, true, .nothing) }
        Core.run(command)
    }

    private static var pointer: CGPoint { Eyes.flip(CGRect(origin: NSEvent.mouseLocation, size: .zero)).origin }

    /// The selection, otherwise the paragraph at a place.
    private static func find(in app: pid_t, or place: CGPoint?, _ size: String) throws -> Found? {
        var secret: Refusal?
        do { if let found = try Eyes.selection(in: app) { return found } } catch let refusal as Refusal where refusal.notice == Refusal.password.notice { secret = refusal }
        if let place, let found = try Eyes.block(at: place, exactly: size == "sentence" || size == "word") { return found }
        if let secret { throw secret }
        return nil
    }

    /// Acts once the key is up and it is known what there is to read.
    private static func act() {
        guard released else { return }
        switch seen {
        case .waiting: return
        case .text(let found): finish { read(found, tap: true) }
        case .refused(let refusal): finish { Core.state.busy ? Core.run("toggle").void : tell(refusal) }
        case .nothing: finish {
            if Core.state.busy { return Core.run("toggle").void }
            if app == getpid() { return }
            let (place, size) = (pointer, Core.state.settings.begin)
            look(orSay: .nothing) { try Sight.page(at: place, exactly: size == "sentence") }
        }
        }
    }

    private static func finish(_ then: () -> Void) {
        (released, seen) = (false, .waiting)
        then()
        Stage.refresh()
    }

    // MARK: Reading

    static func tell(_ refusal: Refusal) { Core.run("tell", ["text": refusal.notice]) }

    /// Reads what was found, unless something newer began meanwhile.
    static func read(_ found: Found, _ size: String? = nil, tap: Bool = false) {
        let answer = Core.run("read", found.request(size ?? Core.state.settings.begin).merging(["tap": tap, "request": request, "waited": tap ? CACurrentMediaTime() - letGo : 0]) { $1 })
        guard let id = answer["reading"] as? Int else { return }
        reading = found
        guard !found.isWhole else { return }
        pages.async {
            guard let page = found.page() else { return }
            DispatchQueue.main.async {
                let around = page.request("page").merging(["reading": id]) { $1 }
                if Core.run("around", around)["sizes"] != nil { reading = page }
                Stage.refresh()
            }
        }
    }

    /// Reads from a picture, and says so while it takes.
    private static func look(orSay nothing: Refusal, _ find: @escaping () throws -> Found?) {
        let number = request
        isLooking = true
        Stage.refresh()
        Eyes.queue.async {
            let result = Result { try find() }
            DispatchQueue.main.async {
                guard number == request, isLooking else { return }
                isLooking = false
                switch result {
                case .success(let found?): read(found)
                case .success: tell(nothing)
                case .failure(let error): tell(error as? Refusal ?? nothing)
                }
                Stage.refresh()
            }
        }
    }

    /// A box was drawn while the key was held.
    private static func box(_ box: CGRect?) {
        guard let box else { return held ? () : cancel() }
        used = true
        request = it_begin()
        look(orSay: .box) { try Sight.read(box) }
    }

    static func clipboard() {
        let board = NSPasteboard.general, hidden = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"].map { NSPasteboard.PasteboardType($0) }
        if board.availableType(from: hidden) != nil { return tell(.password) }
        guard let text = board.string(forType: .string), !text.blank else { return tell(Refusal(notice: "Nothing readable has been copied.")) }
        cancel()
        // Copied text is nowhere on the screen, so there is no more of it either.
        reading = nil
        Core.run("read", ["text": text])
    }

    /// The letters of a picture do not move along when the user scrolls.
    static func lose() { reading = nil }
}

extension Dictionary { var void: Void { () } }
