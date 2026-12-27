import AppKit

/// The line to the program that started this one. It says what to show, and
/// hears what the user does. When it ends, so does this program.
enum Core {
    struct Word: Decodable, Equatable { var word, say: String }

    struct Practised: Decodable, Equatable {
        struct Word: Decodable, Equatable { var text: String, seconds: Double }
        var firstSoundMs: Double, words: [Word]
    }

    struct Settings: Decodable, Equatable {
        var key = "option", begin = "paragraph", speed = 1.25, silence = 0.5, softer = true
        var ownWords: [Word] = [], welcomed = false, menuBar = false
    }

    struct State: Decodable {
        var status = "idle", notice: String?, settings = Settings()
        var size: String?, sizes: [String] = [], reading: Int?
        /// The text, when only one word is being read.
        var oneWord: String?
        var maySeeText = false, maySeeScreen = false, login: Bool?
        /// The permission that the notice is about.
        var missing: String?
        var holding = false, drawing = false, looking = false, resting = false
        /// The words light up in the app they came from.
        var inPlace = false
        /// A place in the picture that is being read.
        var picture: CGPoint?
        /// How the practice sentence went, for a moment after its end.
        var practised: Practised?
        var busy: Bool { status != "idle" }
    }

    private struct Message: Decodable {
        struct Mark: Decodable { var word: CGRect, boxes: [CGRect]? }
        var state: State?, line: [String]?, now: Int?, mark: Mark?
        var ask: Int?
    }

    private(set) static var state = State()

    static func listen() {
        Thread.detachNewThread {
            while let line = readLine() { DispatchQueue.main.async { hear(Data(line.utf8)) } }
            exit(0)
        }
    }

    private static let decoder: JSONDecoder = {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }()

    private static func hear(_ line: Data) {
        guard let said = try? decoder.decode(Message.self, from: line) else { return }
        if let number = said.ask {
            let question = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any] ?? [:]
            say(App.answer(question).merging(["answer": number]) { $1 })
        } else if let new = said.state {
            let before = state
            state = new
            Stage.refresh(before)
        } else if let words = said.line {
            Bar.shared.line(words, now: said.now ?? 0)
        } else if let mark = said.mark {
            Marks.shared.show(word: mark.word, in: mark.boxes)
        } else {
            Marks.shared.clear()
        }
    }

    private static func say(_ message: [String: Any]) {
        guard let line = try? JSONSerialization.data(withJSONObject: message) else { return }
        FileHandle.standardOutput.write(line + [10])
    }

    static func run(_ name: String, _ more: [String: Any] = [:]) { say(more.merging(["do": name]) { $1 }) }
}

/// Tests let time pass by themselves.
enum Time {
    static var now: () -> Double = CACurrentMediaTime
    static var after: (Double, @escaping () -> Void) -> Void = { DispatchQueue.main.asyncAfter(deadline: .now() + $0, execute: $1) }
}

/// Between places that count from the top and places that count from the bottom.
func flip(_ rect: CGRect) -> CGRect {
    CGRect(x: rect.minX, y: (NSScreen.screens.first?.frame.height ?? 0) - rect.maxY, width: rect.width, height: rect.height)
}
