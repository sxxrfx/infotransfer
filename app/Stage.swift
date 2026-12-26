import AppKit

/// Shows what the core says is going on.
enum Stage {
    private static var wideUntil = 0.0
    private static var scrolls: Any?

    static func refresh(_ before: Core.State) {
        let state = Core.state
        // The bar shows everything for a moment after a change, then only what is needed.
        if (state.status, state.size, state.reading, state.settings.speed) != (before.status, before.size, before.reading, before.settings.speed) {
            wideUntil = CACurrentMediaTime() + 3.5
            after(3.6, show)
        }
        // Letting go of the key leaves a box that is being drawn; Escape ends that too.
        if state.holding, !before.holding { Veil.shared.show() } else if !state.holding, !state.drawing { Veil.shared.hide() }

        let picture = state.picture != nil && (state.looking || state.busy)
        if picture, scrolls == nil {
            // Over another window it moves something else. Of another app's event the place is one on the screen.
            scrolls = NSEvent.addGlobalMonitorForEvents(matching: .scrollWheel) { if Marks.shared.isOn(windowAt: $0.locationInWindow) { Core.run("lose") } }
        } else if !picture {
            scrolls.map(NSEvent.removeMonitor)
            scrolls = nil
        }
        show()
        App.icon()
        App.keys()
        Windows.shared.refresh()
    }

    static func show() {
        let state = Core.state
        var view = Bar.Look(isHolding: state.holding, speed: state.settings.speed)
        if let notice = state.notice {
            // A notice comes first: it says why something else is not happening.
            (view.notice, view.missing) = (notice, state.missing)
        } else if state.looking {
            view.isLooking = true
        } else if state.busy || state.resting {
            view.now = state.busy ? state.status == "paused" ? .paused : .reading : .resting
            (view.sizes, view.size) = (state.sizes, state.size)
            view.hasLine = state.busy && !state.inPlace
            view.isSmall = view.now == .reading && !view.isHolding && !Bar.shared.isHovered && CACurrentMediaTime() > wideUntil
        }
        Bar.shared.show(view)
    }
}
