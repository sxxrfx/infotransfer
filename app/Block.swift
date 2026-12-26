import CoreGraphics

/// A paragraph seen in a picture, as the helper hands it to the app.
struct Block: Codable {
    struct Word: Codable { var from, length: Int; var place: CGRect }
    var text = "", frame = CGRect.null, words: [Word] = [], isHead = false
    var last = CGRect.null
}
