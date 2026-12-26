# Draw a box

The user holds the reading key and drags over anything on the screen. The text in the box is read, also when it is part of a picture.

## Sub-features

- `box-hint` shows a hint after the key is held for a third of a second.
- `box-picture` reads and marks the letters of a picture.
- `box-empty` says so when the box has no text.
- `box-escape` never starts after Escape.
- `box-late` never interrupts a newer reading.
- `area-command` does the same from the command line.
- `box-unprepared` reads the box within seconds also when macOS has not prepared text recognition.

## How to get to it (user POV)

- Hold the reading key until the hint is there, then drag.
- Run `it read-area <x> <y> <width> <height>`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- A display of its own with a page on it: `$D prove draw-a-box` makes both, because a box on the user's screen would read what the user has there.

- **Hold.** `it key down pid=$P`. After 0.35 s `state` has `holding` `true`.
- **Draw.** `it draw <x> <y> 860 60` and `it key up`. `looking` is `true` for a moment, then `text` is the first paragraph and `marked` is `true`.
- **Change your mind.** `it key escape` while `looking` is `true`. `status` stays `idle`.
- **All of it.** Run `$D prove draw-a-box`. The log and the pictures are in `target/proof/draw-a-box`.

## Gotchas

- `draw` is refused until the hint is there.
- macOS prepares text recognition for the first picture and throws that away whenever the disk is nearly full. Preparing takes 5 to 70 seconds. The first box then takes up to 7 seconds, further ones are read the quick way at once, and that way gets some words wrong.
- Text in pictures needs the Screen Recording permission of the program that runs `drive.py`.
