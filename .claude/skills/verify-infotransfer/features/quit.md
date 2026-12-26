# Quit

Quitting ends everything the app has started, also in the middle of a sentence.

## Sub-features

- `quit-command` ends both programs from the command line.
- `quit-button` does the same from the settings.

## How to get to it (user POV)

- Open the settings and choose `Quit`, or press Command-Q there.
- Run `it quit`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Quit.** Run `$D it read "One two three."`, then `$D it quit`. Neither `pid` nor `window_pid` of `state` runs any more.
- **All of it.** Run `$D prove quit`. The log and the pictures are in `target/proof/quit`.

## Gotchas

- After `$D it quit` run `$D stop` too. It ends the made-up pages.
