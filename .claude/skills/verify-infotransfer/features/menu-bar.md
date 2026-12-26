# The picture in the menu bar

Five small bars in the menu bar show that something is read. They can stay for good.

## Sub-features

- `menu-not-waiting` is not there while the app waits.
- `menu-while-reading` comes with a reading and goes with it.
- `menu-always` stays when the user wants that, and the settings say what it costs.
- `menu-click` opens the settings when it is chosen.

## How to get to it (user POV)

- Read something and look at the menu bar.
- Open the settings and choose `while reading` in the sentence.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Read.** Run `$D it read "One two three."`. `menu_bar` in `state` is `true` until it ends.
- **Keep it.** Run `$D it show settings`, `$D click "Menu bar"` and `$D click "Always show in the menu bar"`. After `$D it close` `menu_bar` stays `true`.
- **All of it.** Run `$D prove menu-bar`. The log and the pictures are in `target/proof/menu-bar`.

## Gotchas

- In hidden copies the picture has no width, so the user's menu bar does not move.
