// The helper that looks at a part of the screen, or at one window there: Sight x y width height hidden [window]
// `hidden` is the program whose windows are left out.
// It starts itself again with the picture and `read` or `quick` at the end. Without words it only gets ready.

import AppKit
import ScreenCaptureKit
import Vision

enum Look {
    /// While a program that took a picture lives, macOS gives no other one a picture. So this one ends at once.
    static func take(_ numbers: [Double]) async -> Int32 {
        guard numbers.count >= 5 else { return 1 }
        let area = CGRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3])
        guard let image = try? await picture(of: area, hiding: numbers[4], window: numbers.dropFirst(5).first) else { return 1 }
        return pass(image, area, "read") == nil ? 1 : 0
    }

    /// Starts this program again with the picture. The answer goes where ours would.
    private static func pass(_ image: CGImage, _ area: CGRect, _ way: String) -> Process? {
        let again = Process(), pipe = Pipe()
        again.executableURL = Bundle.main.executableURL
        again.arguments = [area.minX, area.minY, area.width, area.height].map { "\($0)" } + [way]
        again.standardInput = pipe
        guard let data = NSBitmapImageRep(cgImage: image).tiffRepresentation, (try? again.run()) != nil else { return nil }
        try? pipe.fileHandleForWriting.write(contentsOf: data)
        try? pipe.fileHandleForWriting.close()
        return again
    }

    static func passed() -> CGImage? { NSBitmapImageRep(data: FileHandle.standardInput.readDataToEndOfFile())?.cgImage }

    /// The accurate way needs a model that macOS prepares for the first look, and again after a full disk made it
    /// throw that away. A quiet Mac takes 5 seconds for it, a busy one up to 70. The quick way needs no model, but it
    /// gets 5 to 8 words in 100 wrong, and the accurate one less than 1.
    static func read(_ image: CGImage, _ area: CGRect) -> Int32 {
        // While another one has the model prepared, there is nothing to wait for.
        guard flock(open(Bundle.main.executablePath ?? "", O_RDONLY), LOCK_EX | LOCK_NB) == 0 else { return readQuickly(image, area) }
        var accurate: [Line]?
        let done = DispatchSemaphore(value: 0)
        DispatchQueue.global().async {
            accurate = lines(of: image, in: area, .accurate)
            done.signal()
        }
        let isReady = done.wait(timeout: .now() + 6) == .success
        if isReady, accurate != nil { return tell(accurate) }
        // In one program the quick way would wait until the accurate one is prepared.
        guard let quick = pass(image, area, "quick") else { return 1 }
        quick.waitUntilExit()
        // The app has its answer when this closes. The model is still wanted for the next picture.
        FileHandle.standardOutput.closeFile()
        if !isReady {
            alarm(300)
            done.wait()
        }
        return quick.terminationStatus
    }

    static func readQuickly(_ image: CGImage, _ area: CGRect) -> Int32 { tell(lines(of: enlarged(image, area) ?? image, in: area, .fast)) }

    /// The quick way sees small letters better when there are three dots for each point.
    private static func enlarged(_ image: CGImage, _ area: CGRect) -> CGImage? {
        guard let page = CGContext(data: nil, width: Int(area.width * 3), height: Int(area.height * 3), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        page.interpolationQuality = .high
        page.draw(image, in: CGRect(x: 0, y: 0, width: page.width, height: page.height))
        return page.makeImage()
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
    static func practice() -> CGImage? {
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

// The app waits for the answer, so this must end even when macOS gives no picture.
alarm(20)
let words = CommandLine.arguments.dropFirst(), numbers = words.compactMap(Double.init)
let area = numbers.count == 4 ? CGRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3]) : .zero
switch words.last {
case nil: exit(Look.practice().map { Look.read($0, .zero) } ?? 1)
case "read": exit(Look.passed().map { Look.read($0, area) } ?? 1)
case "quick": exit(Look.passed().map { Look.readQuickly($0, area) } ?? 1)
default: exit(await Look.take(numbers))
}
