# Point at a paragraph

With nothing selected, the user points at a paragraph and taps. The Mac reads from that paragraph, also when the letters are only in a picture.

## Sub-features

- `point-text` reads the paragraph or the page at a place in a native app.
- `point-web` does the same in a web page.
- `point-picture` reads the paragraph of a picture.

## How to get to it (user POV)

- Point at text in any app, with nothing selected, and tap the reading key.
- Run `it read-point <x> <y> <size>`, with a size of `sentence`, `paragraph`, `section` or `page`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page web` has printed the process number of a made-up page, `$P` below.
- The page's window has its corner at 100 points from the left; `drive.py` asks cua-driver for the exact place.
- A web page has to be on a display of its own, like the picture, because WebKit says what is at a place only where the page can be seen.

- **Point.** Run `$D it read-point 300 <y> paragraph pid=$P`. The answer has the paragraph at that place as `text`.
- **Ask for the page.** Run the same with `page`. In a web page the paragraph starts at once, and `text` in `state` grows to the whole page a moment later.
- **A picture.** Needs a display of its own, which `$D prove point-at-a-paragraph` makes and takes away again.
- **All of it.** Run `$D prove point-at-a-paragraph`. The log and the pictures are in `target/proof/point-at-a-paragraph`.

## Gotchas

- `key tap pid=` does not use the pointer, because that is the user's. `read-point` takes the same way through the app as pointing does.
- Without `pid` the place is looked up in the window that is there on the user's screen.
- A window that nobody can see has no picture. That is why the picture is put on a display of its own.
