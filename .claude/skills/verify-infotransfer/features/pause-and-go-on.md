# Pause and go on

A tap while something is read pauses it. The next tap goes on from the same word.

## Sub-features

- `pause-tap` pauses with a tap and stays at the same word.
- `go-on-tap` goes on from there with the next tap.
- `pause-command` does the same from the command line.
- `pause-long` lets the voice go after twenty seconds of pause, and still goes on at once.
- `pause-hanging-app` pauses at once even when the app in front does not answer.
- `pause-lock` pauses when the Mac sleeps or its screen locks.

## How to get to it (user POV)

- Tap the reading key while the same text is selected, or nothing is.
- Run `it pause` and `it resume`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page text select=2` has printed the process number of a made-up page, `$P` below.
- `$D it key tap pid=$P` has started a reading.

- **Pause.** Run `$D it key tap pid=$P`. `status` is `paused`, and `word` stays the same.
- **Go on.** Run the same again. `status` is `reading`, and `reading` has the same number as before.
- **A hanging app.** Stop the page with `kill -STOP $P` and tap. `$D it wait for=paused seconds=0.3` answers `ok`.
- **All of it.** Run `$D prove pause-and-go-on`. The log and the pictures are in `target/proof/pause-and-go-on`.

## Gotchas

- A tap with another selection starts that one. It does not pause.
- A second tap within the time the app in front needs to answer goes on again.
