import AppKit

/// The one set of commands, and what the core says is going on.
enum Core {
    struct Word: Decodable, Equatable { var word, say: String }

    struct Settings: Decodable, Equatable {
        var key = "option", begin = "paragraph", speed = 1.25, silence = 0.5, softer = true
        var ownWords: [Word] = [], welcomed = false
    }

    struct State: Decodable {
        var status = "idle", notice: String?, settings = Settings()
        /// What is being read, and where it starts in its page.
        var text: String?, from: Int?
        var reading: Int?, size: String?, sizes: [String] = []
        var voiceInMemory = false
        var busy: Bool { status != "idle" }
    }

    private(set) static var state = State()

    private static let decoder: JSONDecoder = {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }()

    private static func take(_ answer: UnsafeMutablePointer<CChar>?) -> Data {
        guard let answer else { return Data() }
        defer { it_free(answer) }
        return Data(bytes: answer, count: strlen(answer))
    }

    static func look() {
        if let new = try? decoder.decode(State.self, from: take(it_state())) { state = new }
    }

    @discardableResult
    static func run(_ name: String, _ more: [String: Any] = [:]) -> [String: Any] {
        let answer = json(more.merging(["do": name]) { _, name in name }).withCString { take(it_command($0)) }
        return (try? JSONSerialization.jsonObject(with: answer)) as? [String: Any] ?? [:]
    }

    static func json(_ value: Any) -> String {
        (try? JSONSerialization.data(withJSONObject: value)).flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
    }
}

func onMain<T>(_ work: () -> T) -> T {
    Thread.isMainThread ? work() : DispatchQueue.main.sync(execute: work)
}

func after(_ seconds: Double, _ work: @escaping () -> Void) {
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: work)
}

/// Something the user should be told instead of silence.
struct Refusal: Error {
    let notice: String
    static let text = Refusal(notice: "InfoTransfer needs your permission to see text.")
    static let screen = Refusal(notice: "InfoTransfer needs your permission to see the screen.")
    static let password = Refusal(notice: "Passwords are never read aloud.")
    static let nothing = Refusal(notice: "There is no text to read here.")
    static let box = Refusal(notice: "There is no text in that box.")
}
