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
- **Small.** 9.4 MB on disk, and 4 to 8 MB of memory while it waits.

It needs a Mac with Apple silicon and macOS 14 or later. It reads English.

This is the second version, written anew. There is no download of it yet, so build it as below. The app under
[Releases](https://github.com/sxxrfx/infotransfer/releases) and on the [website](https://sxxrfx.github.io/infotransfer/)
is still the first one, with its last code at [`bf8f420`](https://github.com/sxxrfx/infotransfer/tree/bf8f420).

## Build from source

You need Rust and Apple's Command Line Tools.

```sh
sh app/build.sh
open "target/InfoTransfer 2.app"
```

[How to try it](docs/TRY-IT.md) · [Why it is built this way](docs/DECISIONS.md) · [The numbers](docs/BUDGET.md)

## The code

| | |
|---|---|
| `src/` | The core in Rust: the key, the text of other apps, pronunciation, voice, sound, settings, commands |
| `app/` | The windows in Swift, a program that runs only while there is something to show, and `Sight`, which reads pictures |
| `data/` | The voice and the word list |
| `tools/` | Scripts that made `data/` and the icon |
| `.claude/skills/` | Two checks: every feature in the built app, and Escape in every order of events |

[How to run the tests and checks](docs/TRY-IT.md#check-it) · [What was checked last](docs/VERIFIED.md)

## Licence

Apache 2.0. The voice and word lists come from others; see [NOTICE](NOTICE).
