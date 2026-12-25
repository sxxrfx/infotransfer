import AppKit

/// Reads text from the picture on the screen. A small helper program does the
/// work, so that the large system libraries it needs are never in this app.
enum Sight {
    static var allowed: Bool { CGPreflightScreenCaptureAccess() }

    static func ask() {
        CGRequestScreenCaptureAccess()
        Eyes.openSettings("Privacy_ScreenCapture")
    }

    /// Makes the first real look quick.
    static func prepare() {
        let helper = Process()
        (helper.executableURL, helper.qualityOfService) = (Bundle.main.url(forAuxiliaryExecutable: "Sight"), .background)
        helper.standardOutput = FileHandle.nullDevice
        try? helper.run()
    }

    /// All text in a part of the screen, or in the one window that is there. Waits; not for the main thread.
    static func read(_ area: CGRect, window: Int? = nil, app: pid_t = 0) throws -> Found? {
        guard allowed else { throw Refusal.screen }
        let helper = Process(), pipe = Pipe()
        helper.executableURL = Bundle.main.url(forAuxiliaryExecutable: "Sight")
        helper.arguments = [area.minX, area.minY, area.width, area.height].map { "\(Int($0.rounded()))" } + (window.map { ["\($0)"] } ?? [])
        helper.standardOutput = pipe
        try helper.run()
        let answer = pipe.fileHandleForReading.readDataToEndOfFile()
        helper.waitUntilExit()
        let blocks = (try? JSONDecoder().decode([Block].self, from: answer)) ?? []
        var found = Found.join(blocks.map { block in
            Found(block.text, app: app, isHead: block.isHead, frame: { block.frame }) { range in
                block.words.first { $0.from <= range.location && range.location < $0.from + $0.length }?.place
            }
        })
        found?.isWhole = true
        found?.isPicture = true
        return found
    }

    /// The text of the window at a place, from the paragraph at that place on.
    static func page(at place: CGPoint, in only: pid_t? = nil, exactly: Bool) throws -> Found? {
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[CFString: Any]] ?? []
        for window in windows where window[kCGWindowLayer] as? Int == 0 {
            guard let box = (window[kCGWindowBounds] as? NSDictionary).flatMap({ CGRect(dictionaryRepresentation: $0) }), box.contains(place),
                  let app = window[kCGWindowOwnerPID] as? pid_t, app != getpid(), only ?? app == app else { continue }
            guard var found = try read(box, window: window[kCGWindowNumber] as? Int, app: app),
                  let i = found.blocks.firstIndex(where: { $0.frame()?.insetBy(dx: -8, dy: -8).contains(place) == true }) else { return nil }
            found.at = exactly ? found.letter(at: place, in: i) : found.blocks[i].letters.location
            return found
        }
        return nil
    }
}
