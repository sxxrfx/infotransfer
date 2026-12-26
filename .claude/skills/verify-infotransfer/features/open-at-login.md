# Open at login

The app can open by itself when the user logs in.

## Sub-features

- `login-says` shows whether it does.
- `login-change` changes it.

## How to get to it (user POV)

- Open the settings and choose `Don't open` in the sentence.
- Run `it login`, `it login on` or `it login off`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Ask.** Run `$D it login`. `on` is `false` for a copy that was never switched on.
- **See it.** Run `$D it show settings` and `$D click "At login"`. `$D controls` lists `Open when I log in`.
- **All of it.** Run `$D prove open-at-login`. The log and the pictures are in `target/proof/open-at-login`.

## Gotchas

- Do not press the switch or run `login on`. It changes the login items of the person whose Mac this is.
