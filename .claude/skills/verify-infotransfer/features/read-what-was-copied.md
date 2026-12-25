# Read what was copied

The user copies something, for example from an app whose text the Mac cannot see, and has it read.

## Sub-features

- `copied-read` reads it from the button in the settings.
- `copied-command` reads it from the command line.
- `copied-secret` refuses what a password manager has marked as secret.
- `copied-nothing` says so when nothing readable was copied.

## How to get to it (user POV)

- Open the settings and choose `Read what I copied`.
- Run `it read-clipboard`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `target/proof/page copy "Hello there."` has put a text on the clipboard for tests.

- **The button.** Run `$D it show settings` and `$D click "Read what I copied"`. `text` is what was copied.
- **A secret.** Run `target/proof/page copy hidden secret` and `$D it read-clipboard`. `notice` says that passwords are not read.
- **All of it.** Run `$D prove read-what-was-copied`. The log and the pictures are in `target/proof/read-what-was-copied`.

## Gotchas

- Hidden copies use a clipboard of their own, `app.infotransfer.test`. They never see the user's.
- Copied text is nowhere on the screen, so nothing is marked and there is no more or less of it.
