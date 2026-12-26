# Passwords

A password field is never read aloud. The app says so.

## Sub-features

- `password-refused` reads nothing and says "Passwords are never read aloud."

## How to get to it (user POV)

- Put the cursor in a password field and tap the reading key.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page password` has printed the process number of a made-up page, `$P` below.

- **Tap.** Run `$D it key tap pid=$P`. `notice` is "Passwords are never read aloud.", `status` is `idle`, and `text` is empty.
- **All of it.** Run `$D prove passwords`. The log and the pictures are in `target/proof/passwords`.

## Gotchas

- The notice is gone after six seconds.
