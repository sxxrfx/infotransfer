# Let an agent click

An agent can start the user's own cua-driver through the app, so that it shares the app's permission.

## Sub-features

- `drive-on` starts it, and it sees other apps.
- `drive-off` ends it.

## How to get to it (user POV)

- Run `it drive on`. The answer has the socket to give to `cua-driver call ... --socket`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `cua-driver` is installed.

- **Start.** Run `$D controls`. It starts cua-driver, asks it for the windows, and prints their controls.
- **End.** Run `$D it drive off`. `drive` in `state` is `false`.
- **All of it.** Run `$D prove drive-other-apps`. The log and the pictures are in `target/proof/drive-other-apps`.

## Gotchas

- cua-driver refuses a socket whose whole path is longer than 103 letters.
- In hidden copies it draws no pointer.
