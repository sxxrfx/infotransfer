import AppKit

/// Each scene turns a moment in time into shapes, and nothing else.
struct Scene {
    var length: () -> Double
    var still: Double
    var shapes: (Double) -> [Shape]

    static func named(_ name: String) -> Scene {
        switch name {
        case "key": Scene(length: { 4 }, still: 0.9, shapes: key)
        case "begin": Scene(length: { 5 }, still: 2.6, shapes: begin)
        case "pace": Scene(length: { paceTimes().whole }, still: 2, shapes: pace)
        default: Scene(length: { 9 }, still: 3.6, shapes: grow)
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
    private static let keyName = { Core.state.settings.key == "fn" ? "fn" : "⌥" }

    private struct Page {
        /// Every word in order, and the first word of each block.
        var words: [CGRect] = [], starts: [Int] = []
        let sheet = Shape(x: 40, y: 24, w: 320, h: 212, r: 12, fill: Sakura.card, stroke: Sakura.line)

        init() {
            let lengths: [CGFloat] = [34, 22, 46, 28, 38, 18, 42, 30]
            var y: CGFloat = 43
            for (block, rows) in ([[0.92, 0.8, 0.97, 0.62], [0.88, 0.95, 0.7], [0.96, 0.84, 0.5]] as [[CGFloat]]).enumerated() {
                starts.append(words.count)
                for (row, share) in rows.enumerated() {
                    var x: CGFloat = 64, next = block * 3 + row * 2
                    let end = 64 + share * 272
                    while x < end - 12 {
                        let width = min(lengths[next % 8], end - x)
                        words.append(CGRect(x: x, y: y, width: width, height: 8))
                        x += width + 7
                        next += 1
                    }
                    y += 16
                }
                y += 14
            }
        }

        /// The words a size covers, around the second block.
        func piece(_ size: String) -> Range<Int> {
            switch size {
            case "sentence": starts[1]..<starts[1] + 5
            case "paragraph": starts[1]..<starts[2]
            case "section": starts[1]..<words.count
            case "page": 0..<words.count
            default: 0..<0
            }
        }

        /// The sheet with a piece of it tinted, and one word lit.
        func shapes(_ piece: Range<Int>, lit: Int) -> [Shape] {
            [sheet] + piece.map { Shape(x: words[$0].minX - 5, y: words[$0].minY - 5, w: words[$0].width + 10, h: 18, r: 3, fill: Sakura.pick) }
                + words.enumerated().map { i, word in Shape(x: word.minX, y: word.minY, w: word.width, h: 8, r: 4, fill: i == lit ? Sakura.pink : Sakura.edge, alpha: i == lit ? 1 : 0.7) }
        }
    }

    private static func cap(_ x: CGFloat, _ y: CGFloat, _ down: Bool, _ label: String, _ w: CGFloat = 52) -> [Shape] {
        [Shape(x: x, y: y + 5, w: w, h: 44, r: 10, fill: Sakura.edge, alpha: 0.55),
         Shape(x: x, y: y + (down ? 4 : 0), w: w, h: 44, r: 10, fill: down ? Sakura.pink : Sakura.card, stroke: down ? Sakura.pink : Sakura.edge,
               text: label, size: 20, ink: down ? Sakura.goInk : Sakura.ink)]
    }

    private static func hand(_ x: CGFloat, _ y: CGFloat) -> Shape { Shape(x: x, y: y, w: 16, h: 22, kind: .hand) }

    private static func chips(_ sizes: [String], on: String, wide: CGFloat = 88) -> [Shape] {
        [Shape(x: 24, y: 250, w: CGFloat(sizes.count) * wide + 10, h: 34, r: 12, fill: Sakura.back, stroke: Sakura.edge)] + sizes.enumerated().map { i, size in
            Shape(x: 30 + CGFloat(i) * wide, y: 255, w: wide - 4, h: 24, r: 9, fill: size == on ? Sakura.pink : nil, text: size.capitalized, size: 13, ink: size == on ? Sakura.goInk : Sakura.ink)
        }
    }

    private static func talk(_ t: Double, _ alpha: CGFloat) -> [Shape] {
        guard alpha > 0 else { return [] }
        return [Shape(x: 140, y: 252, w: 120, h: 24, r: 12, fill: Sakura.back, stroke: Sakura.edge, alpha: alpha)] + (0..<9).map { i in
            let h = 4 + 9 * abs(sin(t * 5 + Double(i) * 1.1))
            return Shape(x: 160 + CGFloat(i) * 9.5, y: 264 - h / 2, w: 4, h: h, r: 2, fill: Sakura.pink, alpha: alpha)
        }
    }

    /// A tap reads a paragraph; then less, more, and the whole page.
    private static func grow(_ t: Double) -> [Shape] {
        let page = Page(), size = t < 1 ? "" : t < 2.8 ? "paragraph" : t < 4.4 ? "sentence" : t < 5.8 ? "paragraph" : "page", piece = page.piece(size)
        let lit = switch size {
        case "": -1
        case "page": page.starts[1] + 2 + Int((t - 5.8) * 3)
        default: piece.lowerBound + Int((t - (size == "sentence" ? 2.8 : 1)) * 3) % piece.count
        }
        let down = tapped(t, 0.7) || t > 2.5 && t < 3 || t > 4.1 && t < 4.6 || t > 5.5 && t < 6
        return page.shapes(piece, lit: lit) + cap(318, 246, down, keyName()) + (size.isEmpty ? [] : chips(["sentence", "paragraph", "page"], on: size))
    }

    /// What one tap starts with.
    private static func begin(_ t: Double) -> [Shape] {
        let page = Page(), size = Core.state.settings.begin, on = t > 1.3, piece = page.piece(on ? size : ""), moved = ease(t, 0.2, 0.9)
        let start = max(piece.lowerBound, on ? page.starts[1] : 0)
        return page.shapes(piece, lit: on ? start + Int((t - 1.3) * 3.6) % (piece.upperBound - start) : -1)
            + [hand(mix(330, 150, moved), mix(220, 128, moved))] + cap(318, 246, tapped(t, 1.1), keyName()) + (on ? chips([size], on: size, wide: 100) : [])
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

    /// When the first paragraph ends, when the second starts, and the whole.
    private static func paceTimes() -> (first: Double, second: Double, whole: Double) {
        let speed = Core.state.settings.speed, first = 14 / (3.6 * speed), second = first + Core.state.settings.silence
        return (first, second, second + 10 / (3.6 * speed) + 0.8)
    }

    private static func pace(_ t: Double) -> [Shape] {
        let page = Page(), times = paceTimes(), rate = 3.6 * Core.state.settings.speed, quiet = t > times.first && t < times.second
        let lit = quiet ? -1 : t <= times.first ? Int(t * rate) : page.starts[1] + Int((t - times.second) * rate)
        var out = page.shapes(t < times.second ? 0..<page.starts[1] : page.piece("paragraph"), lit: lit)
        if quiet { out.append(Shape(x: 64, y: 109, w: 272 * (t - times.first) / (times.second - times.first), h: 3, r: 1.5, fill: Sakura.pink, alpha: 0.7)) }
        return out + talk(t, quiet ? 0 : 1)
    }
}
