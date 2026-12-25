import AppKit

if let first = CommandLine.arguments.dropFirst().first, !first.hasPrefix("-") { exit(it_command_line()) }

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
app.delegate = App.shared
app.run()
