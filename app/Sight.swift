import AppKit

/// Reads text from the picture on the screen. A small helper program does the
/// work, so that the large system libraries it needs are never in this app.
enum Sight {
    static var allowed: Bool { CGPreflightScreenCaptureAccess() }

    static func ask() {
        CGRequestScreenCaptureAccess()
        Eyes.openSettings("Privacy_ScreenCapture")
    }

    /// The paragraphs inside a part of the screen. Waits; not for the main thread.
    static func read(_ area: CGRect) throws -> [Found] {
        guard allowed else { throw Refusal.screen }
        let helper = Process(), pipe = Pipe()
        helper.executableURL = Bundle.main.url(forAuxiliaryExecutable: "Sight")
        helper.arguments = [area.minX, area.minY, area.width, area.height].map { "\(Int($0.rounded()))" }
        helper.standardOutput = pipe
        try helper.run()
        let answer = pipe.fileHandleForReading.readDataToEndOfFile()
        helper.waitUntilExit()
        return ((try? JSONDecoder().decode([Block].self, from: answer)) ?? []).map { block in
            Found(text: block.text, frame: block.frame) { range in
                block.words.first { $0.from <= range.location && range.location < $0.from + $0.length }?.place
            }
        }
    }
}
