import AppKit
import Carbon.HIToolbox

/// Keeps the bar, the marks and the keys in step with what is being heard.
enum Stage {
    private static var timer: Timer?
    private static var line: (range: NSRange, words: [NSRange]) = (NSRange(), [])
    private static var letters: NSString = ""
    private static var wideUntil = 0.0, restUntil = 0.0
    private static var scrolls: Any?

    static func refresh() {
        let before = Core.state
        Core.look()
        let state = Core.state, now = CACurrentMediaTime()
        if state.text != before.text || state.reading != before.reading {
            (letters, line, boxed) = ((state.text ?? "") as NSString, (NSRange(), []), NSRange())
            misses = 0
        }
        if (state.status, state.size, state.reading, state.settings.speed) != (before.status, before.size, before.reading, before.settings.speed) { wideUntil = now + 3.5 }
        // A finished reading can be read again for a moment; a stopped one is gone.
        if before.busy, !state.busy, state.reading != nil {
            restUntil = now + 4
            after(4.1) { refresh() }
        } else if state.busy || state.reading == nil {
            restUntil = 0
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
        let picture = state.busy && Hands.reading?.isPicture == true
        if picture, scrolls == nil {
            scrolls = NSEvent.addGlobalMonitorForEvents(matching: .scrollWheel) { _ in Hands.lose() }
        } else if !picture {
            scrolls.map(NSEvent.removeMonitor)
            scrolls = nil
        }

        keys(state)
        show()
        App.icon()
        Windows.shared.refresh()
    }

    private static var isResting: Bool { CACurrentMediaTime() < restUntil || restUntil > 0 && Bar.shared.isHovered }

    /// Escape and the arrows are taken only while they mean something.
    private static func keys(_ state: Core.State) {
        guard !App.unseen else { return }
        var keys: [(code: Int, with: Int, act: () -> Void)] = []
        if state.busy || Hands.isBusy || isResting || state.notice != nil { keys.append((kVK_Escape, 0, { Core.run("stop") })) }
        if Hands.isBusy, !Hands.isLooking, state.busy || isResting {
            // With Fn held, the arrows arrive as other keys.
            let fn = state.settings.key == "fn", with = fn ? 0 : optionKey
            keys += [(fn ? kVK_Home : kVK_LeftArrow, with, { Hands.use("less") }), (fn ? kVK_End : kVK_RightArrow, with, { Hands.use("more") }),
                     (fn ? kVK_PageUp : kVK_UpArrow, with, { Hands.use("faster") }), (fn ? kVK_PageDown : kVK_DownArrow, with, { Hands.use("slower") })]
        }
        HotKeys.set(keys)
    }

    static func show() {
        let state = Core.state, look = it_look()
        var view = Bar.Look(isHolding: Hands.isHolding, speed: state.settings.speed)
        let live = state.busy, resting = !live && isResting
        if let notice = state.notice {
            // A notice comes first: it says why something else is not happening.
            view.notice = notice
            view.button = notice == Refusal.text.notice || notice == Refusal.screen.notice
        } else if Hands.isLooking {
            view.isLooking = true
        } else if live || resting {
            view.now = live ? state.status == "paused" ? .paused : .reading : .resting
            (view.sizes, view.size) = (state.sizes, state.size)
            view.hasLine = live && !inPlace
            view.isSmall = view.now == .reading && !view.isHolding && !Bar.shared.isHovered && CACurrentMediaTime() > wideUntil
        }
        Bar.shared.show(view)
        guard state.notice == nil, live || resting else { return Marks.shared.clear() }

        let start = state.from ?? 0
        guard look.status != 0, look.to > look.from, Int(look.from) >= start, Int(look.to) - start <= letters.length else { return }
        let word = NSRange(location: Int(look.from), length: Int(look.to - look.from))
        if view.hasLine {
            let at = word.location - start
            if !NSLocationInRange(at, line.range) { line = findLine(at) }
            Bar.shared.line(line.words.map { letters.substring(with: $0) }, now: line.words.lastIndex { $0.location <= at } ?? 0)
        }
        mark(word, in: NSRange(location: start, length: letters.length))
    }

    /// A line of up to eight words of one paragraph, and not too wide.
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
            place = max(end, place) + max(1, gap.length)
        }
        guard let first = words.first?.location else { return (NSRange(location: at, length: 1), [NSRange(location: at, length: 1)]) }
        return (NSRange(location: first, length: max(place, at + 1) - first), words)
    }

    // MARK: Marking in the other app

    private static var asking = false, ticks = 0, misses = 0
    /// The word marked last and its place, and the piece whose boxes are drawn.
    private static var marked = NSRange(), place: CGRect?, boxed = NSRange()
    /// Whether the words light up in the app they came from.
    static var inPlace: Bool { Hands.reading != nil && misses < 3 }

    private static func mark(_ word: NSRange, in piece: NSRange) {
        ticks += 1
        guard let found = Hands.reading, !asking, word != marked || piece != boxed || ticks % 5 == 0 else { return Hands.reading == nil ? Marks.shared.clear() : () }
        let (old, oldPlace, oldBoxed) = (marked, place, boxed)
        asking = true
        Eyes.queue.async {
            var box = found.spot(word)
            if let spot = box, found.view()?.intersects(spot) == false || !Eyes.isShowing(found.app, at: CGPoint(x: spot.midX, y: spot.midY)) { box = nil }
            // The boxes move when the user scrolls, and more come into view while reading on.
            let moved = word == old ? box != oldPlace : found.block(of: word.location) != found.block(of: old.location)
            let boxes = box != nil && word != piece && (moved || piece != oldBoxed) ? found.boxes(of: piece, around: word.location) : nil
            DispatchQueue.main.async {
                asking = false
                guard Core.state.reading != nil, Core.state.notice == nil else { return }
                misses = box == nil ? misses + 1 : 0
                (marked, place) = (word, box)
                guard let box else { return misses < 3 ? () : Marks.shared.clear() }
                if boxes != nil || word == piece { boxed = piece }
                Marks.shared.show(word: box, in: word == piece ? [] : boxes)
            }
        }
    }
}
