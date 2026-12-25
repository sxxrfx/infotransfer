<p align="center"><img src="docs/icon.png" width="96" height="96" alt=""></p>

# InfoTransfer

Select text anywhere on your Mac, tap one key, and hear it read aloud. Words light up as they
are read. Everything happens on your Mac: no account, no internet, nothing is sent anywhere.

It is made for people with dyslexia, tired eyes or low vision, and for anyone who takes things in
better by listening.

- **One key.** Tap right Option to read what is selected, or the paragraph you point at.
- **Grow and shrink.** From one word to the whole page without selecting again.
- **Pictures too.** Hold the key and draw a box around text that cannot be selected.
- **Teach it words.** Say how a name should sound, and it stays that way.
- **Small.** 9.2 MB on disk, about 25 MB of memory while it waits.

It needs a Mac with Apple silicon and macOS 14 or later. It reads English.

## Build

You need Rust and Apple's Command Line Tools.

```sh
sh app/build.sh
open "target/InfoTransfer 2.app"
```

[How to try it](docs/TRY-IT.md) · [Why it is built this way](docs/DECISIONS.md) · [The numbers](docs/BUDGET.md)

## The code

| | |
|---|---|
| `src/` | The core in Rust: text, pronunciation, voice, sound, settings, commands |
| `app/` | The Mac side in Swift: the key, the text of other apps, windows |
| `data/` | The voice and the word list |
| `tools/` | Scripts that made `data/` and the icon |

`cargo test --lib` runs the tests.

## Licence

Apache 2.0. The voice and word lists come from others; see [NOTICE](NOTICE).
