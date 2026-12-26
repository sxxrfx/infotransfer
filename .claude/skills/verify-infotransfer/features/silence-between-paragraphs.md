# Silence between paragraphs

Between two paragraphs there is real silence, as long as the user wants it.

## Sub-features

- `silence-length` is as long as the setting says.
- `silence-setting` has a slider under its underlined word in the settings.

## How to get to it (user POV)

- Read a text with more than one paragraph.
- Open the settings and choose the seconds in the sentence.
- Run `it set silence=1.5`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Read two paragraphs.** Run `$D it set silence=1.5` and `$D it read $'Warm afternoons.\n\nUnfortunately cold nights.'`. The time from the word `afternoons` to the word `Unfortunately` in `state` is 1.5 s longer than with `silence=0`.
- **The slider.** Run `$D it show settings` and `$D click Wait`. `$D controls` lists an `AXSlider`.
- **All of it.** Run `$D prove silence-between-paragraphs`. The log and the pictures are in `target/proof/silence-between-paragraphs`.

## Gotchas

- The voice itself pauses a little at a full stop. Compare two settings instead of measuring one.
- That the samples in between are zero is checked by `paragraphs_are_apart_as_long_as_the_user_wants` in `src/tests/reading.rs`.
