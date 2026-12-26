# Budget

The aim was ten times better than the old app. Both ran on the same MacBook Air (M4, 16 GB, macOS 27.4) on
26 December 2026, release builds, always in turn. Each number is a median.

| | Old | Aim | New | Better |
|---|---|---|---|---|
| Installed size | 96 MB | 9.6 MB | 9.4 MB | 10x |
| Memory while waiting | 196 MB | 19.8 MB | 3.9 MB | 50x |
| Start to ready | 478 ms | 60 ms | 47 ms | 10x |
| Key release to first sound | 175 ms | 16 ms | 14.8 ms | 12x |
| of that, ours | | | 0.5 ms | |
| Lines of code | 17,133 | 1,706 | 13,181 | 1.3x |

**The lines missed their aim by far.** The app itself went from 12,514 lines to 9,146, tools from 3,245 to 595, and
tests from 1,374 to 3,440. Four parts that the old app took from libraries are ours now, and their lines were not in the
old count: the voice, the pronunciation, the sound output and the calls to macOS. The split into two programs and
the checks added about 4,500 lines to the first version of the new app.

## How it was measured

| | Runs | Range | Failed |
|---|---|---|---|
| Memory, old | 5 | 126 to 205 MB | 0 |
| Memory, new | 5 | 3.9 to 4.0 MB | 0 |
| Start, old | 15 | 439 to 1,370 ms | 0 |
| Start, new | 15 | 42 to 60 ms | 0 |
| First sound, old | 41 | 134 to 200 ms | 1 |
| First sound, new | 40 | 14.7 to 17.9 ms | 0 |

- **Memory** is what `footprint` shows 12 seconds after the start. The old app sometimes showed 126 MB and
  sometimes 196. The reason is not known.
- **Start** ends when the app has answered its first question and can hear the key. The key itself works after
  27 ms. This was at night, on a quiet Mac. The very first start after a build takes about 350 ms, because macOS
  checks the program.
- **First sound** is on the Mac's own speakers, from letting go of the key to the first sound in the
  air, with the delay that the speakers report. The volume was zero, and the output was opened only for this measurement: all
  other tests count the sound and open none. The key was given by command, not by a finger.
  The text was one selected paragraph in a native app, and it was compared with what was read.
- **Waiting** takes no processor time: 0 to 0.02 ms in each of nine seconds.
- **Lines** are all we wrote in code, with tests and tools, without the headers of others:

  ```sh
  git ls-files '*.rs' '*.swift' '*.m' '*.c' '*.py' '*.sh' '*.tla' | xargs cat | wc -l
  ```

### On a busy Mac

The aim for the start holds only while the Mac has time for it. In the morning, at a load
of 20 to 29 on 10 cores, both apps were timed again in turn:

| | Old | New |
|---|---|---|
| Start to ready, 15 runs each | 1,738 ms (783 to 2,497) | 157 ms (98 to 218) |
| Key release to first sound, 40 runs each | 289 ms (134 to 842), 2 failed | 14.9 ms (14.7 to 105), 0 failed |

The two slowest first sounds of the new app, 85 and 105 ms, were each the first tap after a start.

## What stops it from going lower

- **Size.** The voice is 6.9 of the 9.4 MB. Its numbers already take one byte each and are compressed.
- **Memory.** A C program that only listens for a key and knows the sound output takes 2.7 MB. The core
  is 1.2 MB above that.
- **Start.** The same C program needs 30 ms. macOS takes 10 ms to say whether the app may see text, 11 ms for
  the first contact with the window server and 9 to 13 ms for each of the two key taps. The first two now happen at once,
  and the second tap is made after the start.
- **First sound.** 14.2 of the 14.8 ms are the speakers' own: 616 samples of safety and delay that macOS reports, and
  64 samples of buffer, at 48,000 a second. The app hands over 16 samples at a time; the output accepts no fewer than 15.
  It does not crackle: of 136,318 handovers in 45 seconds of reading on a busy Mac, none was late and none was missing.
  Bluetooth headphones take about 160 ms in all, of which 0 to 5 are ours.

## When something is on the screen

The windows are a program of their own, and it runs only while there is something to show.

| | The core | The windows |
|---|---|---|
| Waiting | 3.9 MB | not running |
| Waiting, after something was read | 6.3 MB | not running |
| Reading | 43 MB | 19 MB |
| Settings open | 4 MB | 20 to 25 MB |
| First launch, with its moving picture | 4 MB | 121 to 123 MB |
| First launch, while the result of the practice comes in | 6 MB | 168 MB for a moment, then 60 MB |
| Waiting, with the picture always in the menu bar | 4 MB | 11 MB, and 18 MB after the settings were open |

An earlier version of this file said that an empty menu bar app takes 24 MB. That is true only for a program in
`Contents/MacOS` of an app: there macOS also loads SwiftUI and WebKit into it. The same program takes 12 MB when it lies loose
or in `Contents/Helpers`, which is where ours is now.

## Text in pictures

A drawn box is read by Apple's text recognition in a helper that runs for that one look. The recognition takes 0.13 seconds
for a line and 0.36 for a whole window. When macOS has not prepared its model, or threw it away because the disk was nearly
full, the first answer comes after at most 7 seconds and the next ones after half a second, until the model is
ready. Before this was built in, each took 7 to 69 seconds, and after 20 the user was told that the picture could not
be read.

| Words read wrong, of 952 | Retina screen | Other screens |
|---|---|---|
| The accurate way | 4 | 0, but once it saw none of 68 |
| The quick way, picture as it is | 52 | 360 |
| The quick way, enlarged as we do it | 45 | 77 |

These are seven fonts from 13 to 16 points, dark on light and light on dark.

## Where the wins come from

- **Size.** The old app shipped a general speech engine, a second program for pronunciation and two copies of the word
  lists.
- **Memory.** Nothing about the voice is loaded while waiting. It is read in when the key goes down, and dropped 20
  seconds after the last word.
- **Start.** Only the key and the control line are set up. Voice, windows and text recognition are opened when needed.
- **First sound.** The text is found, spoken and lined up while the key is still down.
