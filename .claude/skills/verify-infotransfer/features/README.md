# What to verify in InfoTransfer

Every feature a user can reach has a file here. Read this page first, then the file of the feature that a change touches.

`$D` stands for `python3 .claude/skills/verify-infotransfer/drive.py`, run from the top of the repository. `it <command>` is a command of the app itself; `$D it <command>` sends it to the hidden copy.

## Baseline preconditions

- `$D doctor` says `ok` to everything.
- The copy was started by `$D start` or `$D prove`. It is hidden, has its volume at zero, takes no keys from the Mac, and keeps its settings in `target/proof/<name>/home`.
- Never drive a copy that you did not start. The user may have one open.

## Driving conventions

- Press controls with `$D click <name>`. It goes through cua-driver and macOS accessibility, the way VoiceOver does. Names are the start of the accessibility name.
- `it key down`, `it key up` and `it key <arrow>` take the same way through the app as the real keys. Always give `pid=<a made-up page>`.
- Read only made-up pages. Never the user's windows, clipboard or screen.
- Wait for a state, not for a time.

## Proof and what is left open

- A proof has the step and what came of it. `log.txt` has both, and `PROVEN` or `BROKEN` with the name of the sub-feature.
- `drive.py` compares the names below `Sub-features` with what was proven. One without a proof counts as failed.
- What cannot be driven is in `OPEN` in `drive.py`, with the reason, and is reported as `not driven`. Do not call it proven.

## Feature entry contract

Each file starts with a title and one paragraph about what the user gets. Then it has exactly these four parts, in this order.

1. `Sub-features` has a short name and one line for each behaviour. `drive.py` reads the names.
2. `How to get to it (user POV)` has every way a user can take.
3. `Driving it with drive.py` starts with `Preconditions:` and pairs each step with a command and what must be seen.
4. `Gotchas` has what wastes or spoils a run.

## Features

- [Read what is selected](./read-a-selection.md): the user selects text in any app and taps the reading key.
- [Point at a paragraph](./point-at-a-paragraph.md): with nothing selected, the user points at a paragraph and taps.
- [Words light up](./words-light-up.md): while the Mac reads, the word being heard is marked on the page it comes from, with its line or paragraph around it.
- [The reading bar](./reading-bar.md): a small bar near the text shows the words being read, how much is read, and what went wrong.
- [Read less or more](./less-and-more.md): while something is read, the user makes it less or more: a word, a sentence, a paragraph, a section, the page.
- [Faster and slower](./speed.md): the user changes the speed, also in the middle of a sentence.
- [Pause and go on](./pause-and-go-on.md): a tap while something is read pauses it.
- [Stop with Escape](./stop.md): Escape ends the reading at once, and nothing that was on its way starts afterwards.
- [Silence between paragraphs](./silence-between-paragraphs.md): between two paragraphs there is real silence, as long as the user wants it.
- [Draw a box](./draw-a-box.md): the user holds the reading key and drags over anything on the screen.
- [Passwords](./passwords.md): a password field is never read aloud.
- [Read what was copied](./read-what-was-copied.md): the user copies something, for example from an app whose text the Mac cannot see, and has it read.
- [Settings](./settings.md): one window with one sentence.
- [Words said your way](./own-words.md): the user teaches Heart how to say a word, and can take that back.
- [Open at login](./open-at-login.md): the app can open by itself when the user logs in.
- [The picture in the menu bar](./menu-bar.md): five small bars in the menu bar show that something is read.
- [The first launch](./first-launch.md): a new user gets one window with three steps: allow, choose, try.
- [Open it again](./open-again.md): opening the app while it runs opens its settings.
- [The command line](./command-line.md): everything the app does can be done and asked from a terminal, with answers in JSON.
- [Let an agent click](./drive-other-apps.md): an agent can start the user's own cua-driver through the app, so that it shares the app's permission.
- [Settings are never lost](./safe-settings.md): a damaged settings file is replaced by the last good copy, and the first version's settings are taken over once.
- [Waiting costs next to nothing](./waiting.md): while nothing is read, one small program waits for the key.
- [Without the permission](./permission.md): macOS lets the app see text in other apps only after the user allows it.
- [When it cannot read](./when-it-cannot-read.md): when something cannot be read, the app says why in one sentence, and never claims to be reading.
- [Quit](./quit.md): quitting ends everything the app has started, also in the middle of a sentence.
