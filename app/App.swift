import AppKit
import Carbon.HIToolbox

/// The window program. It runs only while there is something to show.
final class App: NSObject, NSApplicationDelegate {
    static let shared = App()
    /// For tests: everything works, but nothing is shown.
    static let unseen = ProcessInfo.processInfo.environment["INFOTRANSFER_UNSEEN"] == "1"
    /// For tests: nothing moves, as with Reduce Motion.
    static let still = ProcessInfo.processInfo.environment["INFOTRANSFER_STILL"] == "1"
    /// For tests: a screen of another size.
    static let screen = ProcessInfo.processInfo.environment["INFOTRANSFER_SCREEN"].map { NSSizeFromString($0) }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let pause: (Notification) -> Void = { _ in Core.run("pause") }
        let space = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification, NSWorkspace.sessionDidResignActiveNotification] {
            space.addObserver(forName: name, object: nil, queue: .main, using: pause)
        }
        DistributedNotificationCenter.default().addObserver(forName: Notification.Name("com.apple.screenIsLocked"), object: nil, queue: .main, using: pause)
    }

    /// While this program runs, macOS may take it for the app that was opened again.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        Core.run("show", ["window": "settings"])
        return false
    }

    // MARK: Menu bar

    private static var item: NSStatusItem?
    private static var drawn = ""

    /// Five bars in the menu bar, coloured while there is sound.
    static func icon() {
        let state = Core.state, live = state.status == "reading"
        guard state.busy || state.settings.menuBar else {
            item.map(NSStatusBar.system.removeStatusItem)
            (item, drawn) = (nil, "")
            return
        }
        if item == nil {
            item = NSStatusBar.system.statusItem(withLength: unseen ? 0 : 28)
            item?.button?.target = shared
            item?.button?.action = #selector(click)
        }
        guard let button = item?.button, drawn != "\(live)" else { return }
        drawn = "\(live)"
        let image = NSImage(size: CGSize(width: 18, height: 18), flipped: false) { _ in
            for (i, height) in ([5, 11, 16, 9, 4] as [CGFloat]).enumerated() {
                CGRect(x: 1.5 + CGFloat(i) * 3.3, y: 9 - height / 2, width: 2, height: height).fill(live ? Paint.accent : .black, round: 1)
            }
            return true
        }
        image.isTemplate = !live
        button.image = image
        button.setAccessibilityLabel("InfoTransfer")
    }

    @objc private func click() { Windows.shared.name == "settings" ? Windows.shared.close() : Windows.shared.open("settings") }

    // MARK: Keys without the permission

    private static var monitor: Any?
    private static var escape: EventHotKeyRef?

    /// The core sees no keys until the user allows it. Until then the reading
    /// key works in our own windows, and Escape works while something is read.
    static func keys() {
        let state = Core.state, alone = !unseen && !state.maySeeText
        if alone, monitor == nil {
            monitor = NSEvent.addLocalMonitorForEvents(matching: .flagsChanged) { event in
                let fn = Core.state.settings.key == "fn", flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
                if event.keyCode == (fn ? kVK_Function : kVK_RightOption) { Core.run("key", ["what": flags.isEmpty ? "up" : "down"]) }
                return event
            }
            var kind = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
            InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in Core.run("stop"); return noErr }, 1, &kind, nil, nil)
        } else if !alone, let old = monitor {
            NSEvent.removeMonitor(old)
            monitor = nil
        }
        let wanted = alone && (state.busy || state.notice != nil)
        if wanted, escape == nil {
            RegisterEventHotKey(UInt32(kVK_Escape), 0, EventHotKeyID(signature: 0x4954_5832, id: 1), GetApplicationEventTarget(), 0, &escape)
        } else if !wanted, let old = escape {
            UnregisterEventHotKey(old)
            escape = nil
        }
    }

    // MARK: Questions from the core

    static func answer(_ question: [String: Any]) -> [String: Any] {
        func text(_ name: String) -> String? { question[name] as? String }
        let windows = Windows.shared, bar = Bar.shared

        switch text("do") {
        case "show": windows.open(text("window") ?? "settings", step: (question["step"] as? Int ?? 1) - 1)
        case "close": windows.close()
        case "state":
            return ["window": windows.name ?? NSNull(), "step": windows.step + 1, "controls": windows.window?.contentView?.controls ?? [],
                    "bar": bar.controls, "bar_text": bar.text ?? NSNull(), "marked": Marks.shared.isShowing, "menu_bar": item != nil, "practised": windows.practised.map(told) ?? NSNull(), "window_memory_mb": memory]
        case "press":
            let name = text("name") ?? ""
            guard let view = windows.window?.contentView?.find(name) ?? bar.find(name) else { return ["error": "there is nothing called \(name) to press"] }
            view.press()
        case "screenshot":
            guard let path = text("path") else { return ["error": "path is missing"] }
            guard let data = picture(text("window"), text("look")) else { return ["error": "nothing is open to take a picture of"] }
            do { try data.write(to: URL(fileURLWithPath: path)) } catch { return ["error": error.localizedDescription] }
            return ["path": path]
        case "clipboard":
            // A test never sees what the user copied.
            let board = unseen ? NSPasteboard(name: .init("app.infotransfer.test")) : .general
            let hidden = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"].map { NSPasteboard.PasteboardType($0) }
            return ["hidden": board.availableType(from: hidden) != nil, "text": board.string(forType: .string) ?? NSNull()]
        case "practice": return windows.trial()
        case "draw":
            let sides = question["box"] as? [[Double]] ?? [[0, 0], [0, 0]]
            Veil.shared.pretend(CGRect(x: sides[0][0], y: sides[0][1], width: sides[1][0], height: sides[1][1]))
        default: return ["error": "the window does not know this"]
        }
        return [:]
    }

    private static func told(_ practised: Core.Practised) -> [String: Any] {
        ["first_sound_ms": practised.firstSoundMs, "words": practised.words.map { ["text": $0.text, "seconds": $0.seconds] }]
    }

    private static var memory: Double {
        var usage = task_vm_info_data_t(), count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        withUnsafeMutablePointer(to: &usage) { pointer in
            _ = pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return (Double(usage.phys_footprint) / 1e5).rounded() / 10
    }

    private static func picture(_ name: String?, _ look: String?) -> Data? {
        if name == "marks" { return Marks.shared.isShowing ? Marks.shared.picture().tiffRepresentation.flatMap(NSBitmapImageRep.init)?.representation(using: .png, properties: [:]) : nil }
        let bar = Bar.shared.isShowing && [nil, "bar"].contains(name) ? Bar.shared : nil
        let window = [nil, Windows.shared.name].contains(name) ? Windows.shared.window?.contentView?.superview : nil
        guard let view = window ?? bar, !view.bounds.isEmpty, let image = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return nil }
        view.window?.appearance = look.flatMap { NSAppearance(named: $0 == "light" ? .aqua : .darkAqua) }
        defer { view.window?.appearance = nil }
        view.effectiveAppearance.performAsCurrentDrawingAppearance {
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
            if view !== bar { Paint.back.setFill(); view.bounds.fill() }
            NSGraphicsContext.restoreGraphicsState()
        }
        view.cacheDisplay(in: view.bounds, to: image)
        return image.representation(using: .png, properties: [:])
    }
}
