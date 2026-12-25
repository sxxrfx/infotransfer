// The helper that looks at a part of the screen: Sight x y width height

import AppKit
import ScreenCaptureKit
import Vision

enum Look {
    static func run(_ numbers: [Double]) async -> Int32 {
        guard numbers.count == 4 else { return 2 }
        let area = CGRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3])
        guard let image = try? await picture(of: area) else { return 1 }
        let request = VNRecognizeTextRequest()
        (request.recognitionLevel, request.usesLanguageCorrection) = (.accurate, true)
        guard (try? VNImageRequestHandler(cgImage: image).perform([request])) != nil else { return 1 }
        let lines = (request.results ?? []).compactMap { $0.topCandidates(1).first }.compactMap { Line($0, in: area) }
        FileHandle.standardOutput.write((try? JSONEncoder().encode(blocks(lines))) ?? Data())
        return 0
    }

    private static func picture(of area: CGRect) async throws -> CGImage {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        let middle = CGPoint(x: area.midX, y: area.midY)
        guard let screen = content.displays.first(where: { $0.frame.contains(middle) }) ?? content.displays.first else { throw CancellationError() }
        // Leave out our own rings and captions.
        let filter = SCContentFilter(display: screen, excludingApplications: content.applications.filter { $0.processID == getppid() }, exceptingWindows: [])
        let shot = SCStreamConfiguration(), scale = CGFloat(filter.pointPixelScale)
        shot.sourceRect = area.offsetBy(dx: -screen.frame.minX, dy: -screen.frame.minY)
        (shot.width, shot.height, shot.showsCursor) = (Int(area.width * scale), Int(area.height * scale), false)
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
        return out
    }
}

exit(await Look.run(CommandLine.arguments.dropFirst().compactMap(Double.init)))
