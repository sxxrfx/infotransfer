# Budget

The aim was ten times better than the old app. Both were measured on the same Mac (Apple M4,
16 GB) on 25 December 2026, in turn, with the same Rust version.

| | Old | Aim | New | Better |
|---|---|---|---|---|
| Installed size | 96 MB (app 64, voice files 32) | 9.6 MB | 9.2 MB | 10.4x |
| Memory while waiting | 198 MB | 20 MB | 25 MB | 7.9x |
| Start to ready | 596 ms | 60 ms | 122 ms | 4.9x |
| Key release to first sound | 157 ms | 16 ms | 23 ms | 6.8x |
| Lines of code | 17,062 | 1,706 | 8,591 | 2.0x |

## How it was measured

- **Memory.** `footprint`, 12 seconds after launch, three launches each: old 196 to 198 MB, new
  25, 25 and 30 MB. On the morning of the same day the old app showed 126 MB. The reason for the
  difference is not known.
- **Start.** Median of 15 launches each. Old 440 to 2,001 ms, new 99 to 455 ms.
- **First sound.** On the Mac's own speakers, from letting go of the key to the first audible
  sample, with the speaker's own delay counted. Old: median of 40 taps, no failures. New: median of
  19 taps, 21.6 to 24.1 ms. The first tap after a launch takes 49 to 77 ms because the voice and the
  sound output have to be opened.
- **Lines.** Everything we wrote, with tests, tools and build scripts.

## What stops it from going lower

- **Memory.** An empty menu bar app takes 24 MB on this Mac. InfoTransfer adds about 1 MB.
- **Start.** An empty menu bar app takes 85 to 100 ms to appear.
- **First sound.** 17 of the 23 ms are the delay of the built-in speakers. Bluetooth headphones add
  about 150 ms, and no app can change that.
- **Lines.** The voice, the pronunciation and the sound output are our own code now. The old app
  used libraries for them, and their lines are not in its count.

## Where the wins come from

- **Space.** The voice takes 6.9 MB, the word list 0.9 MB and the program 1.4 MB. The old app shipped
  a general speech engine, a second program for pronunciation and two copies of the word lists.
- **Memory.** Nothing about the voice is loaded while waiting. It is read in when the key goes
  down and dropped 20 seconds after the last word. Reading takes 75 to 120 MB.
- **Start.** Only the menu bar item and the key are set up at launch. Windows, voice and text
  recognition are made when first used.
- **First sound.** The text is captured, spoken and lined up while the key is still down.
- **Code.** No updater, no network, no voice picker and no theme system.
