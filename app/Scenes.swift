import AppKit

/// Each scene turns a moment in time into shapes, and nothing else.
struct Scene {
    var length: () -> Double
    var still: Double
    var shapes: (Double) -> [Shape]

    static func named(_ name: String) -> Scene {
        switch name {
        case "key": Scene(length: { 4 }, still: 0.9, shapes: key)
        case "point": Scene(length: { 7 }, still: 4, shapes: point)
        case "pick": Scene(length: { 7 }, still: 4, shapes: pick)
        case "area": Scene(length: { 7 }, still: 4, shapes: area)
        case "pace": Scene(length: { paceTimes().whole }, still: 2, shapes: pace)
        case "menu": Scene(length: { 6 }, still: 3, shapes: menu)
        default: Scene(length: { 7 }, still: 4, shapes: select)
        }
    }

    static func petals(_ t: Double, in size: CGSize) -> [Shape] {
        (0..<11).map { i in
            let n = Double(i)
            let across = (n * 0.193 + 0.04 * sin(t * 0.6 + n * 2) + 1).truncatingRemainder(dividingBy: 1)
            let down = (t * (0.03 + 0.012 * Double(i % 4)) + n * 0.137).truncatingRemainder(dividingBy: 1.15) - 0.08
            return Shape(x: across * size.width, y: down * size.height, w: 12 + CGFloat(i % 3) * 5, h: 8 + CGFloat(i % 3) * 3,
                         fill: Sakura.petal, alpha: 0.5, kind: .leaf, turn: t * 24 + n * 50)
        }
    }

    /// From 0 to 1 between two moments, soft at both ends.
    private static func ease(_ t: Double, _ from: Double, _ to: Double) -> CGFloat {
        let x = min(1, max(0, (t - from) / (to - from)))
        return x * x * (3 - 2 * x)
    }

    private static func mix(_ a: CGFloat, _ b: CGFloat, _ k: CGFloat) -> CGFloat { a + (b - a) * k }
    private static func tapped(_ t: Double, _ at: Double) -> Bool { t > at && t < at + 0.35 }
    private static func spoken(_ t: Double, _ perSecond: Double = 3.6) -> Double { t > 3 ? (t - 3) * perSecond : -1 }
    private static func voice(_ t: Double) -> CGFloat { ease(t, 2.8, 3.1) - ease(t, 6.6, 6.9) }

    private static let keyName = { Core.state.settings.key == "fn" ? "fn" : "⌥" }

    private struct Page {
        var lines: [[CGRect]] = [[], [], []]
        var boxes: [CGRect] = []
        let sheet = Shape(x: 40, y: 24, w: 320, h: 212, r: 12, fill: Sakura.card, stroke: Sakura.line)

        init() {
            let lengths: [CGFloat] = [34, 22, 46, 28, 38, 18, 42, 30]
            var y: CGFloat = 43
            for (block, rows) in ([[0.92, 0.8, 0.97, 0.62], [0.88, 0.95, 0.7], [0.96, 0.84, 0.5]] as [[CGFloat]]).enumerated() {
                let top = y
                for (row, share) in rows.enumerated() {
                    var x: CGFloat = 64, next = block * 3 + row * 2
                    let end = 64 + share * 272
                    while x < end - 12 {
                        let width = min(lengths[next % 8], end - x)
                        lines[block].append(CGRect(x: x, y: y, width: width, height: 8))
                        x += width + 7
                        next += 1
                    }
                    y += 16
                }
                boxes.append(CGRect(x: 54, y: top - 8, width: 292, height: y - top + 8))
                y += 14
            }
        }

        /// The words, with one block being read and some of it selected.
        func words(reading block: Int, at lit: Double, selected: CGFloat = 0) -> [Shape] {
            var out: [Shape] = []
            for (b, words) in lines.enumerated() {
                for (n, word) in words.enumerated() {
                    let mine = b == block, on = mine && lit >= 0 && Int(lit) == n, done = mine && lit > Double(n)
                    if mine && CGFloat(n) < selected { out.append(Shape(x: word.minX - 4, y: word.minY - 3, w: word.width + 8, h: 14, r: 3, fill: Sakura.pick)) }
                    if on { out.append(Shape(x: word.minX - 4, y: word.minY - 4, w: word.width + 8, h: 16, r: 5, fill: Sakura.glow)) }
                    out.append(Shape(x: word.minX, y: word.minY, w: word.width, h: 8, r: 4, fill: on ? Sakura.pink : Sakura.edge, alpha: on ? 1 : done ? 0.45 : 0.75))
                }
            }
            return out
        }
    }

    private static func cap(_ x: CGFloat, _ y: CGFloat, _ down: Bool, _ label: String, _ w: CGFloat = 52) -> [Shape] {
        [Shape(x: x, y: y + 5, w: w, h: 44, r: 10, fill: Sakura.edge, alpha: 0.55),
         Shape(x: x, y: y + (down ? 4 : 0), w: w, h: 44, r: 10, fill: down ? Sakura.pink : Sakura.card, stroke: down ? Sakura.pink : Sakura.edge,
               text: label, size: 20, ink: down ? Sakura.goInk : Sakura.ink)]
    }

    private static func hand(_ x: CGFloat, _ y: CGFloat) -> Shape { Shape(x: x, y: y, w: 16, h: 22, kind: .hand) }

    private static func ring(_ box: CGRect, _ alpha: CGFloat, thick: CGFloat = 2.5) -> Shape {
        Shape(x: box.minX, y: box.minY, w: box.width, h: box.height, r: 8, stroke: Sakura.pink, thick: thick, alpha: alpha)
    }

    private static func talk(_ t: Double, _ alpha: CGFloat) -> [Shape] {
        guard alpha > 0 else { return [] }
        return [Shape(x: 140, y: 252, w: 120, h: 24, r: 12, fill: Sakura.back, stroke: Sakura.edge, alpha: alpha)] + (0..<9).map { i in
            let h = 4 + 9 * abs(sin(t * 5 + Double(i) * 1.1))
            return Shape(x: 160 + CGFloat(i) * 9.5, y: 264 - h / 2, w: 4, h: h, r: 2, fill: Sakura.pink, alpha: alpha)
        }
    }

    private static func select(_ t: Double) -> [Shape] {
        let page = Page(), dragged = ease(t, 0.7, 2)
        let to = mix(330, 240, ease(t, 1.4, 2))
        return [page.sheet] + page.words(reading: 0, at: spoken(t), selected: dragged * 18)
            + [hand(mix(60, to, dragged), mix(50, 98, dragged))] + cap(300, 246, tapped(t, 2.5), keyName()) + talk(t, voice(t))
    }

    private static func key(_ t: Double) -> [Shape] {
        let fn = keyName() == "fn", beat = t.truncatingRemainder(dividingBy: 2), down = tapped(beat, 0.8)
        var out = cap(6, 150, fn && down, "fn", 44), x: CGFloat = 56
        for (i, (label, w)) in ([("⌃", 44), ("⌥", 44), ("⌘", 56), ("", 104), ("⌘", 56), ("⌥", 44)] as [(String, CGFloat)]).enumerated() {
            out += cap(x, 150, !fn && i == 5 && down, label, w - 4)
            x += w + 2
        }
        let center: CGFloat = fn ? 28 : x - 24, age = (beat - 0.85) / 0.9
        guard age > 0, age < 1 else { return out }
        return out + (0..<3).map { i in
            let k = max(0, age - Double(i) * 0.13) * 110
            return Shape(x: center - k, y: 172 - k, w: 2 * k, h: 2 * k, r: k, stroke: Sakura.pink, thick: 2.5, alpha: (1 - age) * 0.7)
        }
    }

    private static func point(_ t: Double) -> [Shape] {
        let page = Page(), moved = ease(t, 0.3, 1.4)
        return [page.sheet] + page.words(reading: 1, at: spoken(t)) + [ring(page.boxes[1], ease(t, 1.5, 1.8)), hand(mix(330, 200, moved), mix(215, 138, moved))]
            + cap(300, 246, t > 1.5 && t < 2.7, keyName()) + talk(t, voice(t))
    }

    private static func pick(_ t: Double) -> [Shape] {
        let page = Page(), shown = ease(t, 0.9, 1.2), others = shown * (1 - ease(t, 2.6, 2.8))
        var out = [page.sheet] + page.words(reading: 2, at: spoken(t))
        for (i, box) in page.boxes.enumerated() {
            let on = i == 2 && t > 2.2, alpha = i == 2 ? shown : others
            out += [ring(box, alpha, thick: on ? 2.5 : 1.5),
                    Shape(x: box.minX - 12, y: box.minY - 8, w: 24, h: 24, r: 12, fill: on ? Sakura.pink : Sakura.back, stroke: Sakura.pink, alpha: alpha,
                          text: "\(i + 1)", size: 13, ink: on ? Sakura.goInk : Sakura.ink)]
        }
        return out + cap(300, 246, tapped(t, 0.6), keyName()) + cap(240, 246, tapped(t, 2.2), "3") + talk(t, voice(t))
    }

    private static func area(_ t: Double) -> [Shape] {
        let drawn = ease(t, 1, 2.2), lit = spoken(t, 2.6)
        var out = [Shape(x: 40, y: 24, w: 320, h: 212, r: 12, fill: Sakura.card, stroke: Sakura.line),
                   Shape(x: 64, y: 46, w: 272, h: 168, r: 10, fill: Sakura.petal, alpha: 0.55),
                   Shape(x: 250, y: 60, w: 44, h: 44, r: 22, fill: Sakura.back, alpha: 0.8)]
        let words: [(CGFloat, CGFloat, CGFloat)] = [(92, 130, 46), (146, 130, 62), (216, 130, 40), (92, 150, 70), (170, 150, 34), (212, 150, 56), (92, 170, 52), (152, 170, 66)]
        for (i, (x, y, w)) in words.enumerated() {
            let on = lit >= 0 && Int(lit) == i
            if on { out.append(Shape(x: x - 4, y: y - 5, w: w + 8, h: 18, r: 5, fill: Sakura.back)) }
            out.append(Shape(x: x, y: y, w: w, h: 9, r: 4, fill: on ? Sakura.pink : Sakura.ink, alpha: on ? 1 : 0.7))
        }
        if t > 1 { out.append(ring(CGRect(x: 78, y: 116, width: mix(4, 206, drawn), height: mix(4, 76, drawn)), 1)) }
        return out + [hand(78 + 206 * drawn, 116 + 76 * drawn)] + cap(300, 246, tapped(t, 0.5), keyName()) + talk(t, voice(t))
    }

    /// When the first paragraph ends, when the second starts, and the whole.
    private static func paceTimes() -> (first: Double, second: Double, whole: Double) {
        let speed = Core.state.settings.speed, first = 14 / (3.6 * speed), second = first + Core.state.settings.silence
        return (first, second, second + 10 / (3.6 * speed) + 0.8)
    }

    private static func pace(_ t: Double) -> [Shape] {
        let page = Page(), times = paceTimes(), rate = 3.6 * Core.state.settings.speed, quiet = t > times.first && t < times.second
        var out = [page.sheet] + page.words(reading: t < times.second ? 0 : 1, at: t < times.first ? t * rate : t > times.second ? (t - times.second) * rate : 99)
        if quiet { out.append(Shape(x: 64, y: 109, w: 272 * (t - times.first) / (times.second - times.first), h: 3, r: 1.5, fill: Sakura.pink, alpha: 0.7)) }
        return out + talk(t, quiet ? 0 : 1)
    }

    private static func menu(_ t: Double) -> [Shape] {
        let open = ease(t, 1.4, 1.7) - ease(t, 5.3, 5.6), moved = ease(t, 0.3, 1.2)
        var out = [Shape(x: 0, y: 60, w: 400, h: 30, fill: Sakura.card, stroke: Sakura.line)]
        out += ([306, 340, 372] as [CGFloat]).map { Shape(x: $0, y: 70, w: 14, h: 10, r: 3, fill: Sakura.edge, alpha: 0.6) }
        out.append(Shape(x: 258, y: 63, w: 32, h: 24, r: 7, fill: t > 1.2 && t < 5.4 ? Sakura.pick : nil))
        out += ([5, 11, 16, 9, 4] as [CGFloat]).enumerated().map { i, h in Shape(x: 264 + CGFloat(i) * 4.6, y: 75 - h / 2, w: 2.6, h: h, r: 1.3, fill: Sakura.pink) }
        if open > 0 {
            out.append(Shape(x: 196, y: 96, w: 184, h: 142, r: 10, fill: Sakura.card, stroke: Sakura.line, alpha: open))
            out += ["Read selection", "Read clipboard", "Settings…", "Quit"].enumerated().map { i, label in
                Shape(x: 210, y: 106 + CGFloat(i) * 31, w: 150, h: 26, alpha: open, text: label, weight: .medium, left: true)
            }
        }
        return out + [hand(mix(120, 276, moved), mix(200, 80, moved))]
    }
}
