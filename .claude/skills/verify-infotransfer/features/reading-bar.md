# The reading bar

A small bar near the text shows the words being read, how much is read, and what went wrong.

## Sub-features

- `bar-caption` shows the words around the one being heard.
- `bar-correct` offers "Say it differently" for one word, which opens the settings on it.
- `bar-crash` comes back after a crash of the window program, and the voice does not stop.
- `bar-leaves` goes when nothing is read.

## How to get to it (user POV)

- Read anything. The bar comes by itself.
- Read one word, then choose `Say it differently`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page text select=2` has printed the process number of a made-up page, `$P` below.

- **Read.** Run `$D it key tap pid=$P`. `state` has the words in `bar_text` and the buttons in `bar`.
- **See it.** Run `$D it screenshot path=$PWD/target/proof/bar.png window=bar look=light`, and `look=dark` for the other look.
- **Correct a word.** Run `$D it size word`, then `$D click "Say it differently"`. `state` has `window` `settings`, and `$D controls` lists `Said as`.
- **Crash it.** End the process `window_pid` of `state` with `kill -9`. `status` stays `reading`, and `window_pid` is a new one a moment later.
- **All of it.** Run `$D prove reading-bar`. The log and the pictures are in `target/proof/reading-bar`.

## Gotchas

- The bar comes up to a tenth of a second after the sound. Wait for `bar_text`.
- After more than three crashes within a minute the window program is not started again; the voice still works.
