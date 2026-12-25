// The helper that looks at a part of the screen, or at one window there: Sight x y width height hidden [window]
// `hidden` is the program whose windows are left out.
// Without numbers it only gets ready.

import AppKit
import ScreenCaptureKit
import Vision

enum Look {
    static func run(_ numbers: [Double]) async -> Int32 {
        let ready = numbers.count >= 5, area = ready ? CGRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3]) : .zero
        guard let image = ready ? try? await picture(of: area, hiding: numbers[4], window: numbers.dropFirst(5).first) : practice() else { return 1 }
        let request = VNRecognizeTextRequest()
        (request.recognitionLevel, request.usesLanguageCorrection) = (.accurate, true)
        guard (try? VNImageRequestHandler(cgImage: image).perform([request])) != nil else { return 1 }
        let lines = (request.results ?? []).compactMap { $0.topCandidates(1).first }.compactMap { Line($0, in: area) }
        FileHandle.standardOutput.write((try? JSONEncoder().encode(blocks(lines))) ?? Data())
        return 0
    }

    /// The first text that a new program looks for takes macOS five seconds, so that is done beforehand.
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

let numbers = CommandLine.arguments.dropFirst().compactMap(Double.init)
// The app waits for a picture, so that must end even when macOS does not answer. Nobody waits for getting ready.
alarm(numbers.isEmpty ? 300 : 20)
exit(await Look.run(numbers))
