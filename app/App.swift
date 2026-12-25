import AppKit

/// The menu bar app, and the commands that need the Mac itself.
final class App: NSObject, NSApplicationDelegate, NSMenuDelegate {
    static let shared = App()
    /// For tests: everything works, but nothing is shown and no key is taken.
    static let unseen = ProcessInfo.processInfo.environment["INFOTRANSFER_UNSEEN"] == "1"
    private static var item: NSStatusItem?
    private static var driver: Process?
    private static var wasAllowed = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        AXUIElementSetMessagingTimeout(AXUIElementCreateSystemWide(), 0.25)
        let silent = ProcessInfo.processInfo.environment["INFOTRANSFER_SILENT"] == "1"
        let started = it_start(Bundle.main.resourcePath ?? ".", silent, { App.native($0) }, { DispatchQueue.main.async { Stage.refresh() } })
        // The copy that is already running has opened its settings instead.
        guard started == 0 else { exit(0) }
        Core.look()
        let item = NSStatusBar.system.statusItem(withLength: 28)
        item.menu = NSMenu()
        item.menu?.delegate = self
        Self.item = item
        Self.wasAllowed = Eyes.allowed
        Hands.watch()

        let pause: (Notification) -> Void = { _ in Core.run("pause") }
        let space = NSWorkspace.shared.notificationCenter, far = DistributedNotificationCenter.default()
        for name in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification, NSWorkspace.sessionDidResignActiveNotification] {
            space.addObserver(forName: name, object: nil, queue: .main, using: pause)
        }
        far.addObserver(forName: Notification.Name("com.apple.screenIsLocked"), object: nil, queue: .main, using: pause)
        // macOS says that the list changed a moment before the answer does.
        far.addObserver(forName: Notification.Name("com.apple.accessibility.api"), object: nil, queue: .main) { _ in after(0.4) { Self.permission() } }

        if !Core.state.settings.welcomed { Windows.shared.open("welcome") } else if !Eyes.allowed, !Self.unseen { Hands.tell(.text) }
        Stage.refresh()
        after(3) { Self.tidy() }
    }

    /// Gives freed memory back to macOS. Without this it stays with the app:
    /// a closed window, a voice that was put away, and about 40 MB that macOS
    /// itself uses for a moment when another app asks for enhanced accessibility.
    static func tidy() { Eyes.queue.async { malloc_zone_pressure_relief(nil, 0) } }

    private static func permission() {
        guard Eyes.allowed != wasAllowed else { return }
        wasAllowed = Eyes.allowed
        Hands.watch()
        Stage.refresh()
    }

    func applicationShouldHandleReopen(_ app: NSApplication, hasVisibleWindows: Bool) -> Bool {
        Windows.shared.open("settings")
        return false
    }

    func applicationWillTerminate(_ notification: Notification) { Self.driver?.terminate() }

    // MARK: Menu

    private static var drawn = ""

    static func icon() {
        let live = Core.state.status == "reading", look = "\(live)"
        guard let button = item?.button, drawn != look else { return }
        drawn = look
        let image = NSImage(size: CGSize(width: 18, height: 18), flipped: false) { _ in
            for (i, height) in ([5, 11, 16, 9, 4] as [CGFloat]).enumerated() {
                CGRect(x: 1.5 + CGFloat(i) * 3.3, y: 9 - height / 2, width: 2, height: height).fill(live ? Sakura.pink : .black, round: 1)
            }
            return true
        }
        image.isTemplate = !live
        button.image = image
        button.setAccessibilityLabel("InfoTransfer, \(status)")
    }

    static var status: String {
        switch Core.state.status {
        case "idle": Eyes.allowed ? "Ready" : "Needs permission"
        case "paused": "Paused"
        case "starting": "Starting"
        default: "Reading"
        }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        let key = Core.state.settings.key == "fn" ? "fn" : "right ⌥"
        func add(_ title: String, _ act: (() -> Void)?, key: String = "") {
            let item = Item(title, act)
            item.keyEquivalent = key
            menu.addItem(item)
        }
        add(Self.status, nil)
        menu.addItem(.separator())
        // The menu has to close first, so that the other app is in front again.
        add("Read selection   \(key)", { after(0.1) { Hands.down(); Hands.up() } })
        add("Read clipboard", { Hands.clipboard() })
        if Core.state.busy {
            add(Core.state.status == "paused" ? "Go on" : "Pause", { Core.run("toggle") })
            add("Stop   Esc", { Core.run("stop") })
        }
        menu.addItem(.separator())
        add("Speed \(speedText(Core.state.settings.speed))", nil)
        add("Faster   ⌥↑", { Core.run("faster") })
        add("Slower   ⌥↓", { Core.run("slower") })
        menu.addItem(.separator())
        add("Settings…", { Windows.shared.open("settings") }, key: ",")
        add("Quit", { NSApp.terminate(nil) }, key: "q")
    }

    private final class Item: NSMenuItem {
        private let act: (() -> Void)?

        init(_ title: String, _ act: (() -> Void)?) {
            self.act = act
            super.init(title: title, action: act == nil ? nil : #selector(run), keyEquivalent: "")
            target = self
        }

        required init(coder: NSCoder) { fatalError("not used") }
        @objc private func run() { act?() }
    }

    // MARK: Commands

    private static let native: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>? = { request in
        let command = request.flatMap { try? JSONSerialization.jsonObject(with: Data(bytes: $0, count: strlen($0))) } as? [String: Any] ?? [:]
        var answer: [String: Any]
        do { answer = try run(command) } catch {
            let notice = (error as? Refusal)?.notice ?? "\(error)"
            answer = ["ok": false, "error": notice]
        }
        return strdup(Core.json(answer))
    }

    /// Reads a text the way the key would, and answers with it.
    private static func read(_ found: Found?) throws -> [String: Any] {
        guard let found else {
            onMain { Hands.tell(.nothing) }
            throw Refusal.nothing
        }
        onMain {
            Hands.cancel()
            Hands.read(found, tap: false)
        }
        return ["text": found.text]
    }

    private static func frontApp(_ command: [String: Any]) -> pid_t {
        (command["pid"] as? NSNumber)?.int32Value ?? NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0
    }

    private static func run(_ command: [String: Any]) throws -> [String: Any] {
        func number(_ name: String) throws -> Double {
            guard let value = command[name] as? NSNumber else { throw Refusal(notice: "\(name) must be a number") }
            return value.doubleValue
        }
        func text(_ name: String) -> String? { command[name] as? String }

        switch command["do"] as? String {
        case "state": return onMain { state() }
        case "stop": onMain { Hands.cancel() }
        case "read-selection": return try read(Eyes.selection(in: frontApp(command)))
        case "read-clipboard": onMain { Hands.clipboard() }
        case "read-point": return try read(Hands.pointed(CGPoint(x: number("x"), y: number("y")), Core.state.settings.carryOn))
        case "read-area": return try read(Hands.see(CGRect(x: number("x"), y: number("y"), width: number("width"), height: number("height"))))
        case "sections":
            let found = try Hands.list(in: frontApp(command))
            onMain { Hands.cancel(); if !found.isEmpty { Hands.offer(found) } }
            return ["sections": found.enumerated().map { ["number": $0 + 1, "text": $1.text, "frame": [$1.frame.minX, $1.frame.minY, $1.frame.width, $1.frame.height].map { $0.isFinite ? $0 : 0 }] }]
        case "read-section":
            let i = Int(try number("number")) - 1
            guard onMain({ Hands.sections.indices.contains(i) }) else { throw Refusal(notice: "there is no section \(i + 1); list the sections first") }
            onMain { Hands.choose(i) }
        case "key":
            let what = text("what") ?? "tap"
            guard ["down", "up", "tap"].contains(what) else { throw Refusal(notice: "a key goes down, up or tap") }
            onMain {
                if what != "up" { Hands.down() }
                if what != "down" { Hands.up() }
            }
        case "show":
            let name = text("window") ?? "settings"
            guard ["welcome", "settings"].contains(name) else { throw Refusal(notice: "there is a welcome window and a settings window") }
            onMain { Windows.shared.open(name, step: ((command["step"] as? NSNumber)?.intValue ?? 1) - 1) }
        case "close": onMain { Windows.shared.close() }
        case "press":
            let name = text("name") ?? ""
            guard let view = onMain({ Windows.shared.window?.contentView?.find(name) }) else { throw Refusal(notice: "there is nothing called \(name) in the open window") }
            onMain { view.press() }
        case "screenshot":
            guard let path = text("path") else { throw Refusal(notice: "path is missing") }
            guard let data = onMain({ picture(text("window")) }) else { throw Refusal(notice: "nothing is open to take a picture of") }
            try data.write(to: URL(fileURLWithPath: path))
            return ["path": path]
        case "drive": return try onMain { Result { try drive(command["on"] as? Bool ?? (text("on") != "off")) } }.get()
        case "quit": after(0.1) { NSApp.terminate(nil) }
        default: throw Refusal(notice: "the Mac side does not know this command")
        }
        return ["ok": true]
    }

    private static func state() -> [String: Any] {
        var usage = task_vm_info_data_t(), count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        withUnsafeMutablePointer(to: &usage) { pointer in
            _ = pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return ["may_see_text": Eyes.allowed, "may_see_screen": Sight.allowed, "window": Windows.shared.name ?? NSNull(), "step": Windows.shared.step + 1,
                "caption": Caption.shared.text ?? NSNull(), "marks": Marks.shared.kind?.rawValue ?? NSNull(), "marked_in_place": Stage.inPlace,
                "controls": Windows.shared.window?.contentView?.everything.compactMap { ($0 as? Press)?.name } ?? [],
                "drive": driver?.isRunning == true, "memory_mb": (Double(usage.phys_footprint) / 1e5).rounded() / 10, "pid": getpid()]
    }

    private static func picture(_ name: String?) -> Data? {
        if name == "marks" { return Marks.shared.kind == nil ? nil : Marks.shared.picture().tiffRepresentation.flatMap(NSBitmapImageRep.init)?.representation(using: .png, properties: [:]) }
        guard let view = name == "caption" ? Caption.shared.window?.contentView : Windows.shared.window?.contentView ?? Caption.shared.window?.contentView,
              !view.bounds.isEmpty, let image = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return nil }
        view.effectiveAppearance.performAsCurrentDrawingAppearance {
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
            if name != "caption" { Sakura.back.setFill(); view.bounds.fill() }
            NSGraphicsContext.restoreGraphicsState()
        }
        view.cacheDisplay(in: view.bounds, to: image)
        return image.representation(using: .png, properties: [:])
    }

    /// Starts the user's own cua-driver as a child, so that it shares this app's permissions.
    private static func drive(_ on: Bool) throws -> [String: Any] {
        guard on else {
            driver?.terminate()
            driver = nil
            return ["ok": true]
        }
        let home = FileManager.default.homeDirectoryForCurrentUser
        let places = [home.appending(path: ".local/bin/cua-driver"), URL(fileURLWithPath: "/opt/homebrew/bin/cua-driver"), URL(fileURLWithPath: "/usr/local/bin/cua-driver")]
        guard let program = places.first(where: { FileManager.default.isExecutableFile(atPath: $0.path) }) else { throw Refusal(notice: "cua-driver is not installed on this Mac") }
        let socket = (it_folder().map { String(cString: $0) } ?? NSTemporaryDirectory()) + "/drive.sock"
        if driver?.isRunning != true {
            let child = Process()
            (child.executableURL, child.arguments) = (program, ["serve", "--embedded", "--socket", socket])
            child.environment = ProcessInfo.processInfo.environment.merging(["CUA_DRIVER_EMBEDDED": "1", "CUA_DRIVER_HOST_BUNDLE_ID": Bundle.main.bundleIdentifier ?? ""]) { $1 }
            (child.standardOutput, child.standardError) = (FileHandle.nullDevice, FileHandle.nullDevice)
            try child.run()
            driver = child
        }
        return ["socket": socket]
    }
}
