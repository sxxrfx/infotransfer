# Stop with Escape

Escape ends the reading at once, and nothing that was on its way starts afterwards.

## Sub-features

- `escape-stops` stops a reading at once.
- `escape-stays` stays silent afterwards.
- `escape-before` keeps a reading from starting while the key is still held.
- `escape-others` belongs to the other apps while nothing is read.
- `stop-command` does the same from the command line.
- `escape-real` takes the keys and clicks of the Mac only while something is read.

## How to get to it (user POV)

- Press Escape while something is read, or while the reading key is held.
- Run `it stop`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page text select=2` has printed the process number of a made-up page, `$P` below.

- **Stop.** Run `$D it key tap pid=$P`, then `$D it key escape`. The answer has `taken` `true`, and `status` is `idle`.
- **Before it starts.** Run `$D it key down pid=$P`, `$D it key escape` and `$D it key up`. `status` stays `idle`.
- **Nothing to stop.** Run `$D it key escape`. `taken` is `false`, so the app in front gets the key.
- **On the Mac's own keys.** A copy that is not hidden opens without its window program, so nothing shows. macOS lists which events it gets: only the reading key while it waits, keys and clicks too while it reads.
- **All of it.** Run `$D prove stop`. The log and the pictures are in `target/proof/stop`.

## Gotchas

- Escape also takes a notice away, so `taken` is `true` for six seconds after one.
- The order of events behind this is checked in every combination by the skill `verify-order-of-events`.
