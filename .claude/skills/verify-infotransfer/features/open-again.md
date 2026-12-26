# Open it again

Opening the app while it runs opens its settings. There is never a second copy.

## Sub-features

- `again-settings` opens the settings of the copy that runs.
- `again-at-once` leaves one copy running when several are opened at once, also while the old one is closing.

## How to get to it (user POV)

- Double-click the app, or choose it in Spotlight or the Dock, while it runs.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Open it again.** Run `(cd target/proof/by-hand && INFOTRANSFER_HOME=home INFOTRANSFER_UNSEEN=1 INFOTRANSFER_SILENT=1 "../../InfoTransfer 2.app/Contents/MacOS/InfoTransfer")`. It ends within a second, and `state` has `window` `settings` and the old `pid`.
- **All of it.** Run `$D prove open-again`. The log and the pictures are in `target/proof/open-again`.

## Gotchas

- With `open` macOS itself brings the running copy forward and starts nothing. Both ways have to work.
- A copy is known by the folder it uses, so hidden copies do not find the user's.
