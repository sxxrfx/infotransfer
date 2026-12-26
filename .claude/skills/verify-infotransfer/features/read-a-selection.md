# Read what is selected

The user selects text in any app and taps the reading key. The Mac reads exactly that text aloud, at once.

## Sub-features

- `selection-text` reads what is selected in a native app.
- `selection-web` reads what is selected in a web page.
- `selection-soon` is heard within 40 ms of the key coming up, on the Mac's own speakers.
- `selection-none` says so when nothing is selected.
- `selection-fn` works with Fn as the key too.
- `key-real` works with a real press of the key.
- `sound-ear` sounds right to a person.

## How to get to it (user POV)

- Select text in any app and tap right Option, or Fn if that is the key.
- Run `it read-selection`, which takes the app in front, or `it read-selection pid=<process>`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page text select=1` has printed the process number of a made-up page, `$P` below.

- **Tap the key.** Run `$D it key tap pid=$P`. Then `$D it state` has `status` `reading`, `text` with the first paragraph, and `first_sound_ms`.
- **Nothing selected.** Open `$D page text` and run `$D it read-selection pid=<its number>`. The answer is not `ok`, and `state` has the same sentence as `notice`.
- **The other key.** Run `$D it set key=fn` and tap again. It reads as before.
- **All of it.** Run `$D prove read-a-selection`. The log and the pictures are in `target/proof/read-a-selection`.

## Gotchas

- A hidden copy refuses `key tap` without `pid`, because the app in front is the user's.
- For a user, a tap with nothing selected reads what is under the pointer. With `pid` the app only says that there is nothing to read.
- The first tap after a launch is no slower than later ones, but right after the first build macOS checks the app, which takes seconds.
