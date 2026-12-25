# Without the permission

macOS lets the app see text in other apps only after the user allows it. Until then it says what to do, and everything else works.

## Sub-features

- `permission-missing` says what is missing and offers the list.
- `permission-voice` still reads what is given to it.
- `permission-list` opens the list in System Settings.

## How to get to it (user POV)

- Tap the reading key before allowing it, or after taking the permission away.
- Open the settings and choose `can` or `cannot` in the last sentence.

## Driving it with drive.py

Preconditions:

- The built app is not in the Accessibility list, or is switched off there.

- **Open it like the Finder does.** Run `$D prove permission`. It uses `open`, so the copy has only its own permissions and not those of the terminal.
- **Tap.** `read-selection` answers with the sentence that the bar shows, and `bar` has `Open the list`.
- **All of it.** Run `$D prove permission`. The log and the pictures are in `target/proof/permission`.

## Gotchas

- A copy that is started by a terminal has the terminal's permissions. Only `open` shows what a new user sees.
- Every new build is another app for macOS. A permission given to the last build does not count.
