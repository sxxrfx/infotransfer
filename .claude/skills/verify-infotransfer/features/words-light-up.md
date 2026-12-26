# Words light up

While the Mac reads, the word being heard is marked on the page it comes from, with its line or paragraph around it.

## Sub-features

- `marks-show` marks the word and its paragraph on the page.
- `marks-move` moves through every word in order.
- `marks-leave` goes when the reading ends.

## How to get to it (user POV)

- Read anything that is on the screen.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page web select=1` has printed the process number of a made-up page, `$P` below.

- **Read.** Run `$D it key tap pid=$P`. `state` has `marked` `true` and the word being heard as `word`.
- **See the marks.** Run `$D it screenshot path=$PWD/target/proof/marks.png window=marks`. The picture has the word on its darker ground and the frame around the text.
- **Wait for the end.** Run `$D it wait for=idle`. Then `marked` is `false`.
- **All of it.** Run `$D prove words-light-up`. The log and the pictures are in `target/proof/words-light-up`.

## Gotchas

- `read` with a text of its own has nothing to mark, because that text is nowhere on the screen.
- The picture has no page behind the marks. macOS puts them over the other app's window.
- Short words last less than a tenth of a second. Ask for `state` often, or one is missed.
