import AppKit

// Tries the window program from the inside, in one process that shows nothing.
// It believes that the core is at the other end of its line, and time only
// passes when a test says so. `sh tests/windows/run.sh words` runs only the
// tests with "words" in their name.

let report = FileHandle(fileDescriptor: dup(1), closeOnDealloc: false)
let line = (in: Pipe(), out: Pipe())
dup2(line.in.fileHandleForReading.fileDescriptor, 0)
dup2(line.out.fileHandleForWriting.fileDescriptor, 1)
_ = fcntl(line.out.fileHandleForReading.fileDescriptor, F_SETFL, O_NONBLOCK)
for name in ["INFOTRANSFER_UNSEEN", "INFOTRANSFER_STILL"] { setenv(name, "1", 1) }

typealias Fields = [String: Any]
let none = NSNull()

// MARK: The line to the core

var heard = Data(), commands: [Fields] = [], answers: [Int: Fields] = [:], questions = 0
/// Every kind of command that ever came, for the comparison with the core's side.
var kinds: Set<String> = []
func file(_ name: String) -> Any { try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: "tests/line/\(name).json"))) }
let toWindow = file("to-window") as! [Fields], fromWindow = file("from-window") as! Fields
let known = (commands: fromWindow["commands"] as! [Fields], answers: fromWindow["answers"] as! [Fields])

func tell(raw text: String) { line.in.fileHandleForWriting.write(Data((text + "\n").utf8)) }
func tell(_ message: Fields) { tell(raw: String(decoding: try! JSONSerialization.data(withJSONObject: message), as: UTF8.self)) }

func listen() {
    var room = [UInt8](repeating: 0, count: 65536)
    while case let count = read(line.out.fileHandleForReading.fileDescriptor, &room, room.count), count > 0 { heard += room[..<count] }
    while let end = heard.firstIndex(of: 10) {
        let said = try! JSONSerialization.jsonObject(with: heard[..<end]) as! Fields
        heard = Data(heard[(end + 1)...])
        if let number = said["answer"] as? Int { answers[number] = said } else {
            commands.append(said)
            kinds.insert(kind(said))
            check(fits(said, known.commands), "the core does not expect \(plain(said))")
        }
    }
}

/// A question comes after everything that was told before, so its answer means that all of it was done.
@discardableResult func ask(_ what: String, _ more: Fields = [:]) -> Fields {
    questions += 1
    tell(more.merging(["ask": questions, "do": what]) { $1 })
    let end = Date(timeIntervalSinceNow: 10)
    while answers[questions] == nil, Date() < end {
        CFRunLoopRunInMode(.defaultMode, 1, true)
        listen()
    }
    // What the last change left for later.
    while CFRunLoopRunInMode(.defaultMode, 0, true) == .handledSource {}
    listen()
    guard var answer = answers.removeValue(forKey: questions) else { fatalError("no answer to \(what)") }
    answer["answer"] = nil
    return answer
}

/// What was said since the last time.
func said() -> [Fields] {
    ask("state")
    defer { commands = [] }
    return commands
}

/// Whether a value has the names and types of one of the examples. The core's tests ask the same.
func fits(_ value: Any, _ examples: [Any]) -> Bool {
    switch value {
    case let fields as Fields:
        let alike = examples.compactMap { $0 as? Fields }.filter { $0.keys == fields.keys && $0["do"] as? String == fields["do"] as? String }
        return !alike.isEmpty && fields.allSatisfy { name, value in fits(value, alike.map { $0[name]! }) }
    case let list as [Any]:
        let alike = examples.compactMap { $0 as? [Any] }
        return !alike.isEmpty && list.allSatisfy { fits($0, Array(alike.joined())) }
    default: return examples.contains { CFGetTypeID($0 as AnyObject) == CFGetTypeID(value as AnyObject) }
    }
}

func kind(_ command: Fields) -> String { "\(command["do"]!) " + command.keys.filter { $0 != "do" }.sorted().joined(separator: ",") }

func plain(_ value: Any) -> String {
    func tidy(_ value: Any) -> Any {
        switch value {
        case let fields as Fields: fields.mapValues(tidy)
        case let list as [Any]: list.map(tidy)
        case let number as NSNumber where CFNumberIsFloatType(number): (number.doubleValue * 1e4).rounded() / 1e4
        default: value
        }
    }
    return String(decoding: try! JSONSerialization.data(withJSONObject: tidy(value), options: [.sortedKeys, .fragmentsAllowed]), as: UTF8.self)
}

/// The state while nothing happens.
let idle = (toWindow[1]["state"] as! Fields).merging(["login": false]) { $1 }
var now = idle

/// Changes the state; what is not named stays.
func change(_ new: Fields) {
    now.merge(new) { ($0 as? Fields)?.merging($1 as? Fields ?? [:]) { $1 } ?? $1 }
    tell(["state": now])
    ask("state")
}
let reading: Fields = ["status": "reading", "reading": 1, "size": "paragraph", "sizes": ["word", "sentence", "paragraph", "page"]]

// MARK: Time

var clock = 1000.0, later: [(at: Double, work: () -> Void)] = []
Time.now = { clock }
Time.after = { later.append((clock + $0, $1)) }

func pass(_ seconds: Double) {
    let end = clock + seconds
    while let i = later.indices.min(by: { later[$0].at < later[$1].at }), later[i].at <= end {
        let next = later.remove(at: i)
        clock = next.at
        next.work()
    }
    clock = end
}

// MARK: Tests

var broken = 0, tried = 0, current = ""
func check(_ isSo: Bool, _ what: @autoclosure () -> String, _ at: Int = #line) {
    guard !isSo else { return }
    broken += 1
    report.write(Data("BROKEN  \(current), line \(at): \(what())\n".utf8))
}
func same<T: Equatable>(_ is: T, _ should: T, _ what: String = "", _ at: Int = #line) { check(`is` == should, "\(what) \(`is`), and not \(should)", at) }
/// The commands since the last time, all of them and in this order.
func expect(_ all: Fields..., at: Int = #line) { same(said().map(plain), all.map(plain), "it said", at) }

func test(_ name: String, _ work: () -> Void) {
    guard CommandLine.arguments.count < 2 || name.contains(CommandLine.arguments[1]) else { return }
    (current, tried) = (name, tried + 1)
    ask("close")
    (now, later) = (idle, [])
    change([:])
    App.screen = CGSize(width: 1470, height: 860)
    _ = said()
    autoreleasepool(invoking: work)
}

// MARK: What a user sees and does

var bar: Bar { Bar.shared }
var window: NSWindow { Windows.shared.window! }
var content: NSView { window.contentView! }
func texts(_ view: NSView) -> [String] { view.everything.compactMap { $0 is Field ? nil : ($0 as? NSTextField)?.stringValue } }
func sentence() -> String { content.everything.compactMap { ($0 as? Sentence)?.accessibilityLabel() }.first ?? "" }
func slider() -> Slider { content.everything.compactMap { $0 as? Slider }.first! }
func fields() -> [Field] { content.everything.compactMap { $0 as? Field } }

/// Presses a control the way VoiceOver does.
func press(_ name: String, _ at: Int = #line) {
    guard let view = Windows.shared.window?.contentView?.find(name) ?? bar.find(name) else { return check(false, "there is no \(name)", at) }
    same(view.accessibilityLabel()?.hasPrefix(name), true, "VoiceOver says", at)
    check(view.accessibilityPerformPress(), "VoiceOver cannot press it", at)
    ask("state")
}

func key(_ code: UInt16, _ letters: String = "", _ flags: NSEvent.ModifierFlags = []) -> NSEvent {
    NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil, characters: letters, charactersIgnoringModifiers: letters, isARepeat: false, keyCode: code)!
}

func point(_ kind: NSEvent.EventType, _ place: CGPoint, in view: NSView) -> NSEvent {
    NSEvent.mouseEvent(with: kind, location: view.convert(place, to: nil), modifierFlags: [], timestamp: 0, windowNumber: view.window!.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
}

func type(_ text: String, in field: Field) {
    field.window!.makeFirstResponder(field)
    field.currentEditor()!.selectAll(nil)
    (field.currentEditor() as! NSTextView).insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
}

let application = NSApplication.shared
application.setActivationPolicy(.accessory)
application.delegate = App.shared
application.finishLaunching()
App.shared.applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
Core.listen()

test("everything the core says is understood") {
    for message in toWindow {
        tell(message)
        ask("state")
        if let state = message["state"] as? Fields {
            let known = Core.state, set = state["settings"] as! Fields
            same([known.status, known.notice, known.size, known.oneWord, known.missing], ["status", "notice", "size", "one_word", "missing"].map { state[$0] as? String })
            same([known.maySeeText, known.maySeeScreen, known.login, known.holding, known.drawing, known.looking, known.resting, known.inPlace],
                 ["may_see_text", "may_see_screen", "login", "holding", "drawing", "looking", "resting", "in_place"].map { state[$0] as? Bool })
            same([known.settings.key, known.settings.begin, known.status], [set["key"], set["begin"], state["status"]].map { $0 as? String })
            same(known.settings.ownWords.map { ["word": $0.word, "say": $0.say] }, set["own_words"] as! [[String: String]])
            same([known.settings.speed, known.settings.silence], [set["speed"] as! Double, set["silence"] as! Double])
            same([known.settings.softer, known.settings.menuBar, known.settings.welcomed], ["softer", "menu_bar", "welcomed"].map { set[$0] as! Bool })
            same(known.sizes, state["sizes"] as! [String])
            same(known.reading, state["reading"] as? Int)
            let isFull = known.status == "reading"
            same(known.picture, isFull ? CGPoint(x: 150, y: 110) : nil)
            same(known.practised, isFull ? Core.Practised(firstSoundMs: 7.9, words: [.init(text: "The", seconds: 0.21)]) : nil)
        }
        if message["mark"] is Fields { check(Marks.shared.isShowing, "nothing is marked") }
    }
    check(!Marks.shared.isShowing, "the marks stay")
    // Damaged lines and what a newer core might say change nothing.
    change(reading)
    ["", "nonsense", "{\"state\": 5}", "[]", "{\"state\": {\"status\": \"idle\"}}"].forEach(tell(raw:))
    same(ask("sing")["error"] as? String, "the window does not know this")
    same(Core.state.status, "reading")
}

// MARK: The bar

test("the bar shows what can be done now") {
    let sizes = ["Word", "Sentence", "Paragraph", "Page"], speeds = ["Slower", "Faster"], hints = ["Drag", "Read what is in the box"]
    let more = ["← →", "Less or more", "↑ ↓", "Speed"]
    for (new, controls, text, words) in [
        ([:], [], nil, []),
        (reading, sizes + ["Pause"] + speeds, "", ["1.25×"]),
        (["status": "starting"], sizes + ["Pause"] + speeds, "", ["1.25×"]),
        (["in_place": true], sizes + ["Pause"] + speeds, nil, ["1.25×"]),
        (["status": "paused"], sizes + ["Go on"] + speeds, nil, ["1.25×"]),
        (["holding": true], sizes + ["Go on"] + speeds, nil, ["1.25×"] + more + hints),
        (["status": "idle", "resting": true, "holding": false], sizes + ["Read it again"] + speeds, nil, ["1.25×"]),
        // A text from the terminal has nothing around it.
        (["status": "reading", "sizes": [String](), "size": none, "resting": false], ["Pause"] + speeds, nil, ["1.25×"]),
        (["looking": true], [], "Looking at the picture", ["Looking at the picture"]),
        // A notice comes before everything else.
        (["notice": "This is a notice."], [], "This is a notice.", ["This is a notice."]),
        (["notice": "Not allowed.", "missing": "screen"], ["Open the list"], "Not allowed.", ["Not allowed."]),
        (["notice": none, "missing": none, "looking": false, "status": "idle", "holding": true], [], nil, hints),
        (["holding": false], [], nil, []),
    ] as [(Fields, [String], String?, [String])] {
        change(new)
        let state = ask("state")
        same(state["bar"] as! [String], controls, "\(new):")
        same(state["bar_text"] as? String, text, "\(new):")
        same(texts(bar), words, "\(new):")
        same(bar.window?.isVisible ?? false, !(controls + words).isEmpty, "\(new):")
        // Nothing lies over something else or is cut off, on any screen it can be on.
        let parts = bar.subviews
        for (i, part) in parts.enumerated() {
            check(bar.bounds.contains(part.frame), "\(part) is outside of the bar")
            check(!parts[..<i].contains { $0.frame.intersects(part.frame) }, "\(part) lies over another part")
            if let field = part as? NSTextField { check(field.sizeThatFits(CGSize(width: field.frame.width, height: 500)).height <= field.frame.height + 1, "\(field.stringValue) is cut off") }
        }
    }
}

test("the bar is small while nothing changes, and whole under the pointer") {
    func shown() -> [String] { ask("state")["bar"] as! [String] }
    change(reading)
    let whole = shown()
    pass(3.4)
    same(shown(), whole)
    pass(0.3)
    same(shown(), ["Paragraph", "Pause"])
    let event = NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil)!
    bar.mouseEntered(with: event)
    same(shown(), whole)
    bar.mouseExited(with: event)
    same(shown(), ["Paragraph", "Pause"])
    expect(["do": "hover", "on": true], ["do": "hover", "on": false])
    for new in [["settings": ["speed": 1.3]], ["size": "word"], ["status": "paused"], ["status": "reading"], ["reading": 2]] as [Fields] {
        pass(4)
        change(new)
        check(shown().contains("Faster"), "a change of \(new) is not shown whole")
    }
    pass(4)
    change(["holding": true])
    check(shown().contains("Faster"), "it is small while the key is held")
    // Pointed at when it goes: the core has to know that nobody points at it any more.
    bar.mouseEntered(with: event)
    change(idle)
    expect(["do": "hover", "on": true], ["do": "hover", "on": false])
}

test("every button in the bar does what it says") {
    change(reading)
    for name in ["Word", "Sentence", "Paragraph", "Page"] {
        press(name)
        expect(["do": "size", "name": name.lowercased()])
        same(bar.find(name)?.accessibilityValue() as? Int, name == "Paragraph" ? 1 : 0, "VoiceOver says \(name) is")
    }
    for (name, command) in [("Pause", "toggle"), ("Slower", "slower"), ("Faster", "faster")] {
        press(name)
        expect(["do": command])
    }
    change(["status": "paused"])
    press("Go on")
    expect(["do": "toggle"])
    change(["status": "idle", "resting": true])
    press("Read it again")
    expect(["do": "again"])
    for what in ["text", "screen"] {
        change(["notice": "Not allowed.", "missing": what])
        press("Open the list")
        expect(["do": "allow", "what": what])
    }
}

test("the caption shows the words and which one is heard") {
    change(reading)
    tell(["line": ["The", "old", "bridge"], "now": 1])
    same(ask("state")["bar_text"] as? String, "The old bridge")
    let first = shot("bar")
    tell(["line": ["The", "old", "bridge"], "now": 2])
    check(shot("bar") != first, "another word does not light up")
    // The words of the text before must not come back with the next one.
    change(["status": "idle"])
    change(["status": "reading", "reading": 2])
    same(ask("state")["bar_text"] as? String, "")
}

func shot(_ window: String? = nil, _ look: String = "light") -> Data {
    let path = NSTemporaryDirectory() + "infotransfer-\(getpid()).png"
    defer { try? FileManager.default.removeItem(atPath: path) }
    let answer = ask("screenshot", ["path": path, "window": window ?? none, "look": look])
    return answer["error"] == nil ? try! Data(contentsOf: URL(fileURLWithPath: path)) : Data()
}

test("there are pictures of all that is open and of nothing else") {
    for name in ["settings", "welcome", "bar", "marks"] {
        same(ask("screenshot", ["path": "/tmp/none.png", "window": name])["error"] as? String, "nothing is open to take a picture of")
    }
    same(ask("screenshot")["error"] as? String, "path is missing")
    change(reading)
    ask("show", ["window": "settings"])
    check(ask("screenshot", ["path": "/nowhere/at/all.png"])["error"] != nil, "a picture that cannot be saved is no error")
    for name in ["settings", "bar"] {
        let (light, dark) = (shot(name), shot(name, "dark"))
        check(light.count > 2000 && dark.count > 2000 && light != dark, "\(name) looks the same in light and dark")
    }
    tell(["mark": ["word": [[100, 100], [60, 20]], "boxes": [[[100, 100], [200, 20]]]]])
    check(shot("marks").count > 500, "no picture of the marks")
}

// MARK: Marks, box and menu bar

test("marks lie on the word and its piece") {
    let shown = Marks.shared
    func layers() -> [CGRect] { shown.layer!.sublayers!.map(\.frame) + (shown.layer!.sublayers![0].sublayers ?? []).map(\.frame) }
    tell(["mark": ["word": [[100, 100], [60, 20]], "boxes": [[[100, 100], [200, 20]], [[100, 120], [80, 20]]]]])
    same(ask("state")["marked"] as? Bool, true)
    same(shown.window?.frame, NSScreen.screens[0].frame)
    same(Array(layers().dropFirst()), [CGRect(x: 97, y: 98, width: 66, height: 24), CGRect(x: 94, y: 97, width: 212, height: 26), CGRect(x: 94, y: 117, width: 92, height: 26)])
    // Without boxes those from before stay.
    tell(["mark": ["word": [[170, 100], [50, 20]], "boxes": none]])
    ask("state")
    same(layers()[1], CGRect(x: 167, y: 98, width: 56, height: 24))
    same(layers().count, 4)
    tell(["mark": none])
    same(ask("state")["marked"] as? Bool, false)
    same(shown.window?.isVisible, false)
}

test("a box is drawn while the key is held") {
    let veil = Veil.shared
    change(["holding": true])
    same(veil.window?.isVisible, true)
    ask("draw", ["box": [[100, 200], [300, 40]]])
    expect(["do": "drawing"], ["do": "drew", "box": [[100, 200], [300, 40]]])
    same(veil.window?.isVisible, false, "the screen is covered after the box:")
    // Upwards and to the left is a box too; a click is none.
    change(["holding": false])
    change(["holding": true])
    for (from, to, box) in [(CGPoint(x: 400, y: 240), CGPoint(x: 100, y: 200), [[100, 200], [300, 40]]), (CGPoint(x: 9, y: 9), CGPoint(x: 12, y: 200), none)] as [(CGPoint, CGPoint, Any)] {
        veil.mouseDown(with: point(.leftMouseDown, from, in: veil))
        veil.mouseDragged(with: point(.leftMouseDragged, to, in: veil))
        veil.mouseUp(with: point(.leftMouseUp, to, in: veil))
        expect(["do": "drawing"], ["do": "drew", "box": box])
    }
    // Letting go of the key leaves the box that is being drawn; Escape takes it away.
    change(["holding": false])
    change(["holding": true])
    change(["holding": false, "drawing": true])
    same(veil.window?.isVisible, true)
    change(["drawing": false])
    same(veil.window?.isVisible, false)
}

test("the picture in the menu bar is there while something is read, or always") {
    func item() -> NSButton? { NSApp.windows.lazy.compactMap { $0.contentView }.flatMap { [$0] + $0.everything }.compactMap { $0 as? NSStatusBarButton }.first { $0.accessibilityLabel() == "InfoTransfer" } }
    func isThere() -> Bool { ask("state")["menu_bar"] as! Bool }
    check(!isThere(), "it is there while nothing is read")
    change(reading)
    check(isThere(), "it is not there while reading")
    same(item()?.image?.isTemplate, false, "in colour while there is sound:")
    change(["status": "paused"])
    same(item()?.image?.isTemplate, true)
    change(["status": "idle"])
    check(!isThere(), "it stays")
    change(["settings": ["menu_bar": true]])
    check(isThere(), "it does not stay although it should")
    item()?.performClick(nil)
    same(ask("state")["window"] as? String, "settings", "a click opens")
    item()?.performClick(nil)
    check(ask("state")["window"] is NSNull, "the next click does not close them")
    _ = said()
}

test("it pauses when the Mac sleeps and opens the settings when it is opened again") {
    for name in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification, NSWorkspace.sessionDidResignActiveNotification] {
        NSWorkspace.shared.notificationCenter.post(name: name, object: nil)
        expect(["do": "pause"])
    }
    same(App.shared.applicationShouldHandleReopen(application, hasVisibleWindows: false), false)
    expect(["do": "show", "window": "settings"])
}

test("what was copied is told, and whether it is secret") {
    let board = NSPasteboard(name: .init("app.infotransfer.test"))
    for (types, hidden) in [([], false), ([.init("org.nspasteboard.ConcealedType")], true), ([.init("org.nspasteboard.TransientType")], true)] as [([NSPasteboard.PasteboardType], Bool)] {
        board.declareTypes([.string] + types, owner: nil)
        board.setString("Hello", forType: .string)
        types.forEach { board.setString("", forType: $0) }
        let answer = ask("clipboard")
        same(plain(answer), plain(["hidden": hidden, "text": "Hello"]))
        check(fits(answer, known.answers), "the core does not expect \(plain(answer))")
    }
    board.clearContents()
    same(plain(ask("clipboard")), plain(["hidden": false, "text": none]))
    board.releaseGlobally()
}

// MARK: Settings

let words = ["Reading key", "How much to read", "Reading speed", "Wait", "Sound", "My words", "At login", "Menu bar", "Permission"]

test("the settings are one sentence that says what is set") {
    change(["login": none])
    ask("show", ["window": "settings"])
    expect(["do": "window", "name": "settings"], ["do": "login"])
    same(window.title, "InfoTransfer Settings")
    let plain = { sentence().replacingOccurrences(of: "\u{a0}", with: " ") }
    same(plain(), "When I tap right Option, read the paragraph I point at, at 1.25× speed, and wait 0.5 seconds between paragraphs. Make the sound softer. "
        + "Say 0 words my way. Don’t open when I log in. Show the menu bar picture while reading. InfoTransfer can see text in other apps.")
    change(["login": true, "may_see_text": false, "settings": ["key": "fn", "begin": "page", "speed": 2.0, "silence": 1.0, "softer": false, "menu_bar": true, "own_words": [["word": "PR", "say": "pull request"]]]])
    same(plain(), "When I tap Fn, read the page I point at, at 2.0× speed, and wait 1 second between paragraphs. Make the sound as it is. "
        + "Say 1 word my way. Open when I log in. Show the menu bar picture always. InfoTransfer cannot see text in other apps.")
    change(["settings": ["speed": 0.85, "silence": 0.0, "own_words": [["word": "PR", "say": "pull request"], ["word": "a", "say": "b"]]]])
    check(plain().contains("at 0.85× speed, and wait 0.0 seconds") && plain().contains("Say 2 words my way"), plain())
    ask("close")
    expect(["do": "window", "name": none])
}

test("every word in the sentence has its controls, and each does what it says") {
    ask("show", ["window": "settings"])
    _ = said()
    let own = ["Read what I copied", "Quit", "First launch"]
    for (word, controls, commands) in [
        ("Reading key", ["Right ⌥", "Fn"], [["do": "set", "key": "option"], ["do": "set", "key": "fn"]]),
        ("How much to read", ["Sentence", "Paragraph", "Section", "Page"], ["sentence", "paragraph", "section", "page"].map { ["do": "set", "begin": $0] }),
        ("Reading speed", ["Speed", "Hear a sample"], [nil, ["do": "sample"]]),
        ("Wait", ["Silence between paragraphs", "Hear a sample"], [nil, ["do": "sample"]]),
        ("Sound", ["Softer sound", "Hear a sample"], [["do": "set", "softer": false], ["do": "sample"]]),
        ("My words", ["Add a word"], [nil]),
        ("At login", ["Open when I log in"], [["do": "login", "on": true]]),
        ("Menu bar", ["Always show in the menu bar"], [["do": "set", "menu_bar": true]]),
        ("Permission", ["Allowed", "Allowed"], [["do": "allow", "what": "text"]]),
    ] as [(String, [String], [Fields?])] {
        press(word)
        same(ask("state")["controls"] as! [String], words + controls + own, "under \(word) are")
        for (name, command) in zip(controls, commands) {
            guard let command else { continue }
            press(name)
            expect(command)
        }
    }
    press("Read what I copied")
    expect(["do": "read-clipboard"])
    // Switches and choices show what is set, to the eye and to VoiceOver.
    for (word, name, new) in [("Sound", "Softer sound", ["settings": ["softer": false]]), ("At login", "Open when I log in", ["login": true]), ("Menu bar", "Always show in the menu bar", ["settings": ["menu_bar": true]]),
                              ("Reading key", "Fn", ["settings": ["key": "fn"]]), ("How much to read", "Page", ["settings": ["begin": "page"]])] as [(String, String, Fields)] {
        press(word)
        let before = (shot("settings"), content.find(name)?.accessibilityValue() as? Int)
        change(new)
        check(shot("settings") != before.0 && content.find(name)?.accessibilityValue() as? Int != before.1, "\(name) does not show its change")
    }
    press("Sound")
    press("Softer sound")
    press("Menu bar")
    press("Always show in the menu bar")
    press("At login")
    press("Open when I log in")
    expect(["do": "set", "softer": true], ["do": "set", "menu_bar": false], ["do": "login", "on": false])
    // While the sample is read, the same button stops it.
    press("Sound")
    change(["status": "reading"])
    press("Stop the sample")
    expect(["do": "stop"])
    // Both lists of permissions can be opened.
    change(["status": "idle", "may_see_text": false, "may_see_screen": false])
    press("Permission")
    press("Open the list")
    press("Open the screen list")
    expect(["do": "allow", "what": "text"], ["do": "allow", "what": "screen"])
    same(ask("press", ["name": "Sing"])["error"] as? String, "there is nothing called Sing to press")
    ask("press", ["name": "reading KEY"])
    check(content.find("Fn") != nil, "press opens nothing")
}

test("sliders move in steps, stay in their range, and up means more") {
    ask("show", ["window": "settings"])
    for (word, name, low, high, notch) in [("Reading speed", "speed", 0.75, 2, 0.05), ("Wait", "silence", 0, 2, 0.1)] as [(String, String, Double, Double, Double)] {
        press(word)
        _ = said()
        same([slider().accessibilityMinValue() as? Double, slider().accessibilityMaxValue() as? Double], [low, high])
        change(["settings": [name: 1.0]])
        let moves: [(String, () -> Void, Double)] = [
            ("up", { slider().keyDown(with: key(126)) }, 1 + notch), ("down", { slider().keyDown(with: key(125)) }, 1 - notch),
            ("right", { slider().keyDown(with: key(124)) }, 1 + notch), ("left", { slider().keyDown(with: key(123)) }, 1 - notch),
            ("more", { _ = slider().accessibilityPerformIncrement() }, 1 + notch), ("less", { _ = slider().accessibilityPerformDecrement() }, 1 - notch),
            ("1.82", { slider().setAccessibilityValue("1.82") }, name == "speed" ? 1.8 : 1.8), ("99", { slider().setAccessibilityValue(99) }, high), ("-1", { slider().setAccessibilityValue(-1) }, low),
            ("the left end", { slider().mouseDown(with: point(.leftMouseDown, CGPoint(x: 0, y: 45), in: slider())) }, low),
            ("the right end", { slider().mouseDragged(with: point(.leftMouseDragged, CGPoint(x: slider().bounds.maxX, y: 45), in: slider())) }, high),
            ("the middle", { slider().mouseDragged(with: point(.leftMouseDragged, CGPoint(x: slider().bounds.midX, y: 45), in: slider())) }, ((low + high) / 2 / notch).rounded() * notch),
        ]
        for (way, move, value) in moves where abs(value - 1) > notch / 2 {
            move()
            let command = said().first ?? [:]
            check(abs((command[name] as? Double ?? .nan) - value) < 1e-6, "\(way) gives \(command), and not \(value)")
        }
        slider().mouseUp(with: point(.leftMouseUp, .zero, in: slider()))
        slider().setAccessibilityValue(1.0)
        expect()
        same(slider().accessibilityValueDescription(), name == "speed" ? "1.0×" : "1.0 s")
        let before = shot("settings")
        change(["settings": [name: 1.5]])
        check(shot("settings") != before, "the knob does not follow")
    }
}

test("everything can be used from the keyboard") {
    ask("show", ["window": "settings"])
    press("How much to read")
    _ = said()
    let chosen = content.find("Paragraph")!
    window.makeFirstResponder(chosen)
    chosen.keyDown(with: key(124))
    expect(["do": "set", "begin": "section"])
    same((window.firstResponder as? Press)?.name, "Section")
    content.find("Sentence")!.keyDown(with: key(123))
    expect(["do": "set", "begin": "page"])
    for code in [36, 49, 76] as [UInt16] {
        content.find("Read what I copied")!.keyDown(with: key(code))
        expect(["do": "read-clipboard"])
    }
    // Building the window again does not take the focus away.
    window.makeFirstResponder(content.find("Reading speed"))
    press("Reading speed")
    same((window.firstResponder as? Press)?.name, "Reading speed")
    check(content.find("Reading speed")!.acceptsFirstResponder, "the keyboard cannot reach a word")
    check(window.performKeyEquivalent(with: key(13, "w", .command)), "Command-W does nothing")
    check(Windows.shared.window == nil, "Command-W does not close")
}

// MARK: Own words

let PR = ["word": "PR", "say": "pull request"], nguyen = ["word": "Nguyen", "say": "win"]
func own(_ words: Fields...) { change(["settings": ["own_words": words]]) }

test("own words are added, corrected, removed and put back") {
    ask("show", ["window": "settings"])
    press("My words")
    check(texts(content).contains("Add a word that Heart gets wrong."), "nothing says what the list is for")
    press("Add a word")
    same(fields().map(\.placeholderString), ["Written", "Said as"])
    check(fields()[0].currentEditor() != nil, "the first field does not wait for the word")
    type("Nguyen ", in: fields()[0])
    // Return goes on to the empty field, and then saves.
    _ = said()
    fields()[0].currentEditor()!.doCommand(by: #selector(NSResponder.insertNewline))
    expect()
    check(fields()[1].currentEditor() != nil, "Return does not go on to the other field")
    type(" win", in: fields()[1])
    fields()[1].currentEditor()!.doCommand(by: #selector(NSResponder.insertNewline))
    expect(["do": "say-as", "word": "Nguyen", "say": "win", "instead": ""])
    own(nguyen, PR)
    same(fields().map(\.stringValue), ["Nguyen", "win", "PR", "pull request"])
    // A corrected spelling replaces the old one, and the next correction knows that.
    type("Nguyễn", in: fields()[0])
    window.makeFirstResponder(nil)
    expect(["do": "say-as", "word": "Nguyễn", "say": "win", "instead": "Nguyen"])
    own(["word": "Nguyễn", "say": "win"], PR)
    type("ngwin", in: fields()[1])
    window.makeFirstResponder(nil)
    expect(["do": "say-as", "word": "Nguyễn", "say": "ngwin", "instead": "Nguyễn"])
    // Nothing changed, or one side empty: nothing to save.
    type("PR", in: fields()[2])
    type("", in: fields()[3])
    window.makeFirstResponder(nil)
    expect()
    own(nguyen, PR)
    press("Remove")
    expect(["do": "forget", "word": "Nguyen"])
    own(PR)
    press("Put Nguyen back")
    expect(["do": "say-as", "word": "Nguyen", "say": "win"])
    own(PR, nguyen)
    check(content.find("Put Nguyen back") == nil, "it offers what is there already")
}

test("removing a word does not save what was being typed in it") {
    own(PR)
    ask("show", ["window": "settings"])
    press("My words")
    _ = said()
    type("Pull", in: fields()[0])
    press("Remove")
    expect(["do": "forget", "word": "PR"])
    own()
    press("Add a word")
    type("x", in: fields()[0])
    press("Remove")
    expect()
    same(fields().count, 0)
}

test("typing goes on while something else changes, and is saved when the window goes") {
    own(PR, nguyen)
    ask("show", ["window": "settings"])
    press("My words")
    _ = said()
    type("pulled requests", in: fields()[1])
    fields()[1].currentEditor()!.selectedRange = NSRange(location: 6, length: 0)
    change(["status": "reading"])
    own(PR, nguyen, ["word": "a", "say": "b"])
    same(fields()[1].stringValue, "pulled requests")
    same(fields()[1].currentEditor()?.selectedRange, NSRange(location: 6, length: 0))
    expect()
    let closes: [(String, () -> Void, [Fields])] = [
        ("the window closes", { ask("close") }, [["do": "window", "name": none]]),
        ("Quit is pressed", { press("Quit") }, [["do": "quit"]]),
        ("Command-Q is pressed", { _ = window.performKeyEquivalent(with: key(12, "q", .command)) }, [["do": "quit"]]),
        ("another word is opened", { press("Wait") }, []),
        ("another button is pressed", { press("Read what I copied") }, [["do": "read-clipboard"]]),
    ]
    for (what, close, then) in closes {
        current = "typing is saved when \(what)"
        ask("close")
        own(PR)
        ask("show", ["window": "settings"])
        press("My words")
        type("pulled", in: fields()[1])
        _ = said()
        close()
        same(said().map(plain), ([["do": "say-as", "word": "PR", "say": "pulled", "instead": "PR"]] + then).map(plain))
    }
}

test("the usual keys work while typing") {
    own(PR)
    ask("show", ["window": "settings"])
    press("My words")
    type("PRs", in: fields()[0])
    check(window.performKeyEquivalent(with: key(6, "z", .command)), "Command-Z does nothing")
    same(fields()[0].currentEditor()?.string, "PR", "Command-Z leaves")
    check(window.performKeyEquivalent(with: key(6, "Z", [.command, .shift])), "Command-Shift-Z does nothing")
    same(fields()[0].currentEditor()?.string, "PRs", "Command-Shift-Z leaves")
    let editor = fields()[0].currentEditor() as! NSTextView
    // The user's clipboard is not touched: only what needs none is tried, and whether the others are known.
    editor.selectedRange = NSRange(location: 0, length: 0)
    check((window as! Window).performKeyEquivalent(with: key(0, "a", .command)), "Command-A does nothing")
    same(editor.selectedRange, NSRange(location: 0, length: 3))
    for act in [#selector(NSText.cut), #selector(NSText.copy(_:)), #selector(NSText.paste)] { check(editor.responds(to: act), "the field cannot \(act)") }
    check(!(window as! Window).performKeyEquivalent(with: key(7, "x", [.command, .option])), "Command-Option-X is taken")
}

test("a word can be corrected from the bar") {
    change(reading)
    change(["size": "word", "one_word": "Nguyen"])
    press("Say it differently")
    expect(["do": "stop"], ["do": "window", "name": "settings"])
    same(fields().map(\.stringValue), ["Nguyen", ""])
    check(fields()[1].currentEditor() != nil, "the field for the sound does not wait")
    type("win", in: fields()[1])
    window.makeFirstResponder(nil)
    expect(["do": "say-as", "word": "Nguyen", "say": "win", "instead": ""])
    // One that is known already is corrected, not taught twice.
    own(PR, nguyen)
    press("Say it differently")
    same(fields().map(\.stringValue), ["PR", "pull request", "Nguyen", "win"])
    check(fields()[3].currentEditor() != nil, "the field of the known word does not wait")
    // While practising there is nothing to correct.
    ask("show", ["window": "welcome", "step": 3])
    change(["status": "paused"])
    check(bar.find("Say it differently") == nil, "the practice sentence can be corrected")
}

// MARK: Welcome

test("the welcome goes through its steps and ends") {
    change(["settings": ["welcomed": false], "may_see_text": false])
    ask("show", ["window": "welcome"])
    expect(["do": "window", "name": "welcome"])
    func step() -> Int { ask("state")["step"] as! Int }
    same(step(), 1)
    check(texts(content).contains("First, let it see what you select"), "it does not say what is missing")
    press("Open the list")
    expect(["do": "allow", "what": "text"])
    change(["may_see_text": true])
    check(content.find("Open the list") == nil && texts(content).contains("InfoTransfer can see what you select"), "it does not see that this was allowed")
    press("Continue")
    same(step(), 2)
    // Every word of the short sentence has the same controls as in the settings.
    for (word, control) in [("Reading key", "Fn"), ("How much to read", "Section"), ("Reading speed", "Speed"), ("Wait", "Silence between paragraphs")] {
        press(word)
        check(content.find(control) != nil, "\(word) has no \(control)")
    }
    press("How much to read")
    press("Sentence")
    expect(["do": "set", "begin": "sentence"])
    press("Continue")
    same(step(), 3)
    press("Back")
    same(step(), 2)
    press("Step 1")
    same(step(), 1)
    press("Step 3")
    same(step(), 3)
    // Going on ends what is being read.
    change(["status": "reading"])
    press("Back")
    expect(["do": "stop"])
    change(["status": "idle"])
    press("Step 3")
    press("Done")
    expect(["do": "set", "welcomed": true], ["do": "window", "name": none])
    for (asked, step) in [(0, 1), (2, 2), (9, 3)] { same(ask("show", ["window": "welcome", "step": asked]).isEmpty ? ask("state")["step"] as? Int : nil, step) }
    ask("show", ["window": "settings"])
    press("First launch")
    same(ask("state")["window"] as? String, "welcome")
    change(["settings": ["welcomed": true]])
    _ = said()
    ask("close")
    expect(["do": "window", "name": none])
}

test("the practice sentence is told with the place of every word") {
    same(ask("practice").isEmpty, true)
    ask("show", ["window": "welcome", "step": 3])
    let view = Windows.shared.practice!, text = "The first warm week of spring brings the cherry trees into flower, all at once."
    for (chosen, whole) in [(NSRange(location: 0, length: 0), true), (NSRange(location: 4, length: 10), false)] {
        view.setSelectedRange(chosen)
        let answer = ask("practice"), told = answer["sentence"] as! Fields, part = whole ? text : "first warm"
        check(fits(answer, known.answers), "the core does not expect \(plain(answer))")
        same([answer["whole"] as! Bool, told["text"] as! String == part], [whole, true])
        let words = told["words"] as! [Fields]
        same(words.map { (part as NSString).substring(with: NSRange(location: $0["from"] as! Int, length: $0["length"] as! Int)) }, part.filter { !",.".contains($0) }.split(separator: " ").map(String.init))
        // They lie in the window, one after the other, on lines from top to bottom.
        let area = flip(window.frame), places = words.map { word in (word["place"] as! [[Double]]).flatMap { $0 } }.map { CGRect(x: $0[0], y: $0[1], width: $0[2], height: $0[3]) }
        check(places.allSatisfy { area.contains($0) && $0.width > 5 && $0.height > 10 }, "\(places) are not all in \(area)")
        check(zip(places, places.dropFirst()).allSatisfy { $1.minY > $0.minY + 5 || abs($1.minY - $0.minY) < 1 && $1.minX > $0.maxX }, "\(places) are not in order")
    }
    // The selection stays while it is read, as the marks and the size depend on it.
    view.setSelectedRange(NSRange(location: 4, length: 5))
    change(reading)
    same(Windows.shared.practice?.selectedRange(), NSRange(location: 4, length: 5))
}

test("the result of the practice is shown") {
    ask("show", ["window": "welcome", "step": 3])
    func result() -> Result? { content.everything.compactMap { $0 as? Result }.first }
    check(result() == nil, "there is a result before the practice")
    let story: Fields = ["first_sound_ms": 7.9, "words": [["text": "The", "seconds": 0.1], ["text": "first", "seconds": 0.45], ["text": "warm", "seconds": 0.3]]]
    change(["practised": story])
    same(plain(ask("state")["practised"]!), plain(story))
    same(result()?.accessibilityValueDescription(), "first, 0.45 s")
    result()?.keyDown(with: key(124))
    same(result()?.accessibilityValueDescription(), "warm, 0.30 s")
    (0..<5).forEach { _ in _ = result()?.accessibilityPerformDecrement() }
    same(result()?.accessibilityValueDescription(), "The, 0.10 s")
    let at = CGPoint(x: 34 + 62 * 1.5, y: result()!.bounds.height - 40)
    result()?.mouseMoved(with: point(.mouseMoved, at, in: result()!))
    same(result()?.accessibilityValueDescription(), "first, 0.45 s")
    // It stays when the core forgets it, and goes with the step.
    change(["practised": none])
    check(result() != nil, "the result goes by itself")
    change(["practised": ["first_sound_ms": 12.0, "words": [Fields]()]])
    same(content.everything.filter { $0 is Result }.count, 1)
    same(result()?.accessibilityValueDescription(), nil)
    press("Back")
    check(result() == nil, "the result is shown on another step")
}

// MARK: Everything fits

test("everything fits in the windows, on every screen and with every choice") {
    let long: [Fields] = (0..<9).map { ["word": "Donaudampfschifffahrtsgesellschaft \($0)", "say": String(repeating: "a very long way to say it ", count: 4)] }
    func fits(_ what: String) {
        content.layoutSubtreeIfNeeded()
        let all = content.everything.filter { !($0.enclosingScrollView != nil && !($0 is NSScrollView)) && !$0.isHiddenOrHasHiddenAncestor }
        for view in all where view is Press || view is NSTextField || view is Panel || view is Sentence {
            check(content.bounds.insetBy(dx: -0.5, dy: -0.5).contains(view.convert(view.bounds, to: content)), "\(what): \(view) is outside of the window")
        }
        for case let text as NSTextField in all where !(text is Field) {
            check(text.sizeThatFits(CGSize(width: text.frame.width, height: 1000)).height <= text.frame.height + 1, "\(what): \"\(text.stringValue)\" is cut off")
        }
        // Words in the sentence may touch each other; everything else that can be pressed may not.
        let buttons = all.filter { $0 is Button || $0 is Dot || $0 is Slider || $0 is Switch || $0 is Choice || $0 is Sentence || $0 is Field }.map { ($0, $0.convert($0.bounds, to: content)) }
        for (i, one) in buttons.enumerated() {
            for other in buttons[..<i] { check(!one.1.insetBy(dx: 0.5, dy: 0.5).intersects(other.1), "\(what): \(one.0) lies over \(other.0)") }
        }
        let names = all.compactMap { ($0 as? Press)?.name }.filter { !["Allowed", "Remove"].contains($0) }
        same(Set(names).count, names.count, "\(what): two controls have the same name, \(names):")
        check(all.allSatisfy { !($0 is Press) || !($0.accessibilityLabel() ?? "").isEmpty }, "\(what): a control has no name for VoiceOver")
    }
    let screens = [CGSize(width: 1470, height: 860), CGSize(width: 1024, height: 640), CGSize(width: 1080, height: 1800), CGSize(width: 3440, height: 1340)]
    for (key, begin, speed, silence) in [("option", "paragraph", 1.25, 0.5), ("fn", "sentence", 0.85, 2.0)] {
        for owned in [[], long] {
            change(["login": owned.isEmpty, "may_see_text": owned.isEmpty, "may_see_screen": owned.isEmpty, "settings": ["key": key, "begin": begin, "speed": speed, "silence": silence, "own_words": owned]])
            for screen in screens {
                App.screen = screen
                for step in 1...3 {
                    ask("close")
                    ask("show", ["window": "welcome", "step": step])
                    let shape = content.frame.size
                    check(shape.width <= max(900, screen.width) && shape.height <= max(600, screen.height), "\(shape) is larger than the screen \(screen)")
                    for word in step == 2 ? Array(words.prefix(4)) : [""] {
                        if step == 2 { ask("press", ["name": word]) }
                        fits("step \(step) \(word) on \(screen) with \(key)")
                    }
                }
            }
            ask("show", ["window": "settings"])
            for word in words {
                ask("press", ["name": word])
                fits("settings, \(word) with \(owned.count) words and \(key)")
            }
        }
    }
}

test("the moving pictures are whole at every moment") {
    for key in ["option", "fn"] {
        for speed in [0.75, 2.0] {
            change(["settings": ["key": key, "speed": speed, "silence": speed]])
            for name in ["key", "begin", "pace", "grow"] {
                let scene = Scene.named(name), length = scene.length()
                check(length > 1 && length < 60 && scene.still < length, "\(name) lasts \(length) seconds")
                for t in stride(from: 0, through: length, by: length / 97) {
                    for shape in scene.shapes(t) {
                        check([shape.x, shape.y, shape.w, shape.h].allSatisfy(\.isFinite) && shape.w >= 0 && shape.h >= 0, "\(name) at \(t): \(shape)")
                        check(CGRect(x: -40, y: -60, width: 480, height: 420).intersects(CGRect(x: shape.x, y: shape.y, width: max(1, shape.w), height: max(1, shape.h))), "\(name) at \(t): \(shape) is out of the picture")
                    }
                }
            }
        }
    }
}

// MARK: The end

if CommandLine.arguments.count < 2 {
    current = "both sides know the same commands"
    // Two need an event that belongs to another app, or a window that is really on the screen.
    same(Set(known.commands.map(kind)).subtracting(kinds), ["lose ", "key what"], "the window never says")
}

report.write(Data("\(tried) tests of the windows, \(broken) broken\n".utf8))
guard broken == 0 else { exit(1) }
// When the core is gone, so is this program.
atexit { _exit(0) }
try? line.in.fileHandleForWriting.close()
sleep(3)
report.write(Data("BROKEN  it stays although the core is gone\n".utf8))
_exit(1)
