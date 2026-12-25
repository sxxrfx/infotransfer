# Faster and slower

The user changes the speed, also in the middle of a sentence. The reading goes on from the same word.

## Sub-features

- `speed-keys` changes by 0.05 with ↑ and ↓ while the reading key is held.
- `speed-heard` makes the same text take less time.
- `speed-slider` moves with the slider in the settings.
- `speed-range` stays between 0.75 and 2.

## How to get to it (user POV)

- Hold the reading key and press ↑ or ↓.
- Open the settings, choose the speed in the sentence, and move the slider.
- Run `it faster`, `it slower` or `it set speed=1.5`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page text select=2` has printed the process number of a made-up page, `$P` below.
- `$D it key tap pid=$P` has started a reading.

- **Faster.** Run `$D it key down pid=$P`, `$D it key faster` and `$D it key up`. `settings.speed` in `state` is 0.05 more, and `word` does not go back.
- **The slider.** Run `$D it show settings` and `$D click "Reading speed"`. `$D controls` lists an `AXSlider`. cua-driver's `set_value` moves it, as Voice Control does.
- **All of it.** Run `$D prove speed`. The log and the pictures are in `target/proof/speed`.

## Gotchas

- The first word after a change is made anew, so for a moment `word` is empty.
