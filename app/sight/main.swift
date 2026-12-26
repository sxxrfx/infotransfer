// The helper that looks at a part of the screen, or at one window there: Sight x y width height hidden [window] [quick]
// `hidden` is the program whose windows are left out.
// Without numbers it only gets ready.

import AppKit
import ScreenCaptureKit
import Vision

enum Look {
    static func run(_ numbers: [Double]) async -> Int32 {
        let ready = numbers.count >= 5, area = ready ? CGRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3]) : .zero
        guard let image = ready ? try? await picture(of: area, hiding: numbers[4], window: numbers.dropFirst(5).first) : practice() else { return 1 }
        return answer(image, area)
    }

    /// The accurate way needs a model that macOS prepares for the first look, and again after a full disk made it
    /// throw that away. This takes 5 seconds, or 60 on a busy Mac, so until then the quick way gives the answer.
    private static func answer(_ image: CGImage, _ area: CGRect) -> Int32 {
        guard !isQuick else { return tell(lines(of: image, in: area, .fast)) }
        var accurate: [Line]?
        let done = DispatchSemaphore(value: 0)
        DispatchQueue.global().async {
            accurate = lines(of: image, in: area, .accurate)
            done.signal()
        }
        // Once prepared, the accurate way needs less than 0.4 seconds for a whole window.
        let isReady = done.wait(timeout: .now() + 1) == .success
        if isReady, accurate != nil { return tell(accurate) }
        // In one program the quick way would wait for the accurate one to be prepared.
        guard let me = Bundle.main.executableURL, let again = try? Process.run(me, arguments: CommandLine.arguments.dropFirst() + [quick]) else { return 1 }
        again.waitUntilExit()
        // The app has its answer when this closes. The model is still wanted for the next picture.
        FileHandle.standardOutput.closeFile()
        // One helper is enough to get it prepared.
        if !isReady, flock(open(me.path, O_RDONLY), LOCK_EX | LOCK_NB) == 0 {
            alarm(300)
            done.wait()
        }
        return again.terminationStatus
    }

    private static func tell(_ lines: [Line]?) -> Int32 {
        guard let lines, let answer = try? JSONEncoder().encode(blocks(lines)) else { return 1 }
        FileHandle.standardOutput.write(answer)
        return 0
    }

    private static func lines(of image: CGImage, in area: CGRect, _ level: VNRequestTextRecognitionLevel) -> [Line]? {
        let request = VNRecognizeTextRequest()
        (request.recognitionLevel, request.usesLanguageCorrection) = (level, true)
        guard (try? VNImageRequestHandler(cgImage: image).perform([request])) != nil else { return nil }
        return (request.results ?? []).compactMap { $0.topCandidates(1).first }.compactMap { Line($0, in: area) }
    }

    /// Something to read when there is no picture yet, so that the model is prepared before the first one.
    private static func practice() -> CGImage? {
        let page = NSImage(size: CGSize(width: 400, height: 100), flipped: false) {
            NSColor.white.setFill()
            $0.fill()
            NSAttributedString(string: "A warm week", attributes: [.font: NSFont.systemFont(ofSize: 40)]).draw(at: CGPoint(x: 20, y: 20))
            return true
        }
        return page.cgImage(forProposedRect: nil, context: nil, hints: nil)
    }

    private static func picture(of area: CGRect, hiding: Double, window: Double?) async throws -> CGImage {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        let shot = SCStreamConfiguration()
        if let window {
            guard let window = content.windows.first(where: { Double($0.windowID) == window }) else { throw CancellationError() }
            shot.ignoreShadowsSingleWindow = true
            // A picture of one window needs the link to the screen, which this call makes.
            _ = CGMainDisplayID()
            return try await take(SCContentFilter(desktopIndependentWindow: window), area.size, shot)
        }
        let middle = CGPoint(x: area.midX, y: area.midY)
        guard let screen = content.displays.first(where: { $0.frame.contains(middle) }) ?? content.displays.first else { throw CancellationError() }
        // Leave out our own rings and captions.
        let filter = SCContentFilter(display: screen, excludingApplications: content.applications.filter { Double($0.processID) == hiding }, exceptingWindows: [])
        shot.sourceRect = area.offsetBy(dx: -screen.frame.minX, dy: -screen.frame.minY)
        return try await take(filter, area.size, shot)
    }

    private static func take(_ filter: SCContentFilter, _ size: CGSize, _ shot: SCStreamConfiguration) async throws -> CGImage {
        let scale = CGFloat(filter.pointPixelScale)
        (shot.width, shot.height, shot.showsCursor) = (Int(size.width * scale), Int(size.height * scale), false)
        return try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: shot)
    }

    private struct Line {
        var text: String, frame: CGRect, words: [Block.Word] = []

        init?(_ seen: VNRecognizedText, in area: CGRect) {
            func place(_ range: Range<String.Index>) -> CGRect? {
                guard let box = try? seen.boundingBox(for: range)?.boundingBox else { return nil }
                return CGRect(x: area.minX + box.minX * area.width, y: area.minY + (1 - box.maxY) * area.height, width: box.width * area.width, height: box.height * area.height)
            }
            let letters = seen.string
            guard let whole = place(letters.startIndex..<letters.endIndex) else { return nil }
            (text, frame) = (letters, whole)
            for word in letters.split(whereSeparator: \.isWhitespace) {
                guard let place = place(word.startIndex..<word.endIndex) else { continue }
                let range = NSRange(word.startIndex..<word.endIndex, in: letters)
                words.append(Block.Word(from: range.location, length: range.length, place: place))
            }
        }
    }

    /// Lines of the same height, close together and above each other, are one paragraph.
    private static func blocks(_ lines: [Line]) -> [Block] {
        var out: [Block] = []
        for line in lines {
            let i = out.lastIndex { block in
                let tall = block.last.height, gap = line.frame.minY - block.last.maxY
                return abs(line.frame.height - tall) < tall * 0.35 && gap > -tall * 0.5 && gap < tall * 0.75
                    && line.frame.minX < block.last.maxX && line.frame.maxX > block.last.minX
            }
            var block = i.map { out[$0] } ?? Block()
            if block.text.hasSuffix("-"), line.text.first?.isLowercase == true {
                block.text.removeLast()
            } else if !block.text.isEmpty {
                block.text += " "
            }
            let start = block.text.utf16.count
            block.text += line.text
            block.words += line.words.map { Block.Word(from: start + $0.from, length: $0.length, place: $0.place) }
            (block.frame, block.last) = (block.frame.union(line.frame), line.frame)
            if let i { out[i] = block } else { out.append(block) }
        }
        // Clearly larger letters than most lines have are a heading.
        let heights = lines.map(\.frame.height).sorted(), usual = heights.isEmpty ? 0 : heights[heights.count / 2]
        for i in out.indices { out[i].isHead = out[i].last.height > usual * 1.3 }
        return out
    }
}

let quick = "quick", isQuick = CommandLine.arguments.last == quick
let numbers = CommandLine.arguments.dropFirst().compactMap(Double.init)
// The app waits for the answer, so this must end even when macOS gives no picture.
alarm(20)
exit(await Look.run(numbers))
