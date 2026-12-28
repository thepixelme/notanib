// Asks AppKit's own text view what each of a Mac's editing keys does, and
// prints it as a table. Nothing appears on screen.
//
//     swift scripts/appkit-keys.swift > crates/app/src/editor/appkit.txt
//
// A test holds the editor to the table. Left out, because it differs on
// purpose: up and down in the middle of a line, which depend on the font.
import AppKit

let text = "First line, with **bold** words.\n\nSecond paragraph: it's snake_case, 3.14 and Tiếng Việt.\nThird\n"
let all = text as NSString
let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 2000, height: 600))
let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
window.contentView = view
view.isRichText = false

let back = "AndModifySelection:"
let keys: [(String, [String])] = [
    ("left", ["moveLeft:"]),
    ("right", ["moveRight:"]),
    ("alt-left", ["moveWordLeft:"]),
    ("alt-right", ["moveWordRight:"]),
    ("cmd-left", ["moveToLeftEndOfLine:"]),
    ("cmd-right", ["moveToRightEndOfLine:"]),
    ("ctrl-a", ["moveToBeginningOfParagraph:"]),
    ("ctrl-e", ["moveToEndOfParagraph:"]),
    ("alt-up", ["moveBackward:", "moveToBeginningOfParagraph:"]),
    ("alt-down", ["moveForward:", "moveToEndOfParagraph:"]),
    ("cmd-up", ["moveToBeginningOfDocument:"]),
    ("cmd-down", ["moveToEndOfDocument:"]),
    ("shift-left", ["moveLeft" + back]),
    ("shift-right", ["moveRight" + back]),
    ("alt-shift-left", ["moveWordLeft" + back]),
    ("alt-shift-right", ["moveWordRight" + back]),
    ("cmd-shift-left", ["moveToLeftEndOfLine" + back]),
    ("cmd-shift-right", ["moveToRightEndOfLine" + back]),
    ("ctrl-shift-a", ["moveToBeginningOfParagraph" + back]),
    ("ctrl-shift-e", ["moveToEndOfParagraph" + back]),
    ("alt-shift-up", ["moveParagraphBackward" + back]),
    ("alt-shift-down", ["moveParagraphForward" + back]),
    ("cmd-shift-up", ["moveToBeginningOfDocument" + back]),
    ("cmd-shift-down", ["moveToEndOfDocument" + back]),
    ("backspace", ["deleteBackward:"]),
    ("delete", ["deleteForward:"]),
    ("alt-backspace", ["deleteWordBackward:"]),
    ("alt-delete", ["deleteWordForward:"]),
    ("cmd-backspace", ["deleteToBeginningOfLine:"]),
    ("ctrl-k", ["deleteToEndOfParagraph:"]),
]
let second = all.range(of: "Second").location
let third = all.range(of: "Third").location
let places: [(Int, Int)] = [
    (0, 0), (8, 0), (second - 1, 0), (second, 0), (second + 20, 0), (third - 1, 0),
    (all.length, 0), (6, 6), (second + 7, 9), (8, second),
]
// Pairs of keys, for what a selection does when it turns around.
let pairs = [
    ["cmd-shift-left", "cmd-shift-right"], ["alt-shift-up", "alt-shift-down"],
    ["cmd-shift-up", "cmd-shift-down"], ["alt-shift-left", "alt-shift-right"],
    ["alt-shift-right", "alt-shift-left"], ["shift-left", "shift-right"],
    ["ctrl-k", "ctrl-k"], ["alt-down", "alt-down"], ["alt-up", "alt-up"],
]

func press(_ key: String) {
    for command in keys.first(where: { $0.0 == key })!.1 { view.doCommand(by: Selector(command)) }
}

/// Bytes, since that is how the editor counts.
func bytes(_ text: String, _ at: Int) -> Int {
    (text as NSString).substring(to: at).utf8.count
}

func row(_ place: (Int, Int), _ pressed: [String]) {
    let range = NSRange(location: place.0, length: place.1)
    view.string = text
    view.setSelectedRange(range)
    pressed.forEach(press)
    let now = view.selectedRange()
    let columns = [
        "\(bytes(text, range.location))..\(bytes(text, NSMaxRange(range)))",
        pressed.joined(separator: " "),
        "\(bytes(view.string, now.location))..\(bytes(view.string, NSMaxRange(now)))",
        view.string == text ? "" : view.string.replacingOccurrences(of: "\n", with: "¶"),
    ]
    print(columns.joined(separator: "\t"))
}

print(text.replacingOccurrences(of: "\n", with: "¶"))
for place in places {
    for (key, _) in keys { row(place, [key]) }
}
for place in places.prefix(7) {
    for pair in pairs { row(place, pair) }
}
