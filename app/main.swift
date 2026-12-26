import AppKit

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
app.delegate = App.shared
Core.listen()
app.run()
