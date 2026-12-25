# Budget

Ten times better than the old app, which was measured on an Apple M4 with 16 GB.

| | Old | Budget | New |
|---|---|---|---|
| Installed size | 96 MB (app 64, voice files beside it 32) | 9.6 MB | |
| Memory while waiting | 126 MB | 12.6 MB | |
| Start to ready | 700 ms (median of 6) | 70 ms | |
| Key release to first sound | 172 ms (median of 20) | 17 ms | |
| Lines of code | 17,062 | 1,706 | |

## Where the wins come from

- **Space.** The voice is the floor: 7.8 MB. The old app shipped a general speech engine, a
  second program for pronunciation and two copies of the word lists. None of those exist now.
  Words the small letter network already gets right are not stored.
- **Memory.** Nothing about the voice is loaded while waiting. It is read in when the key goes
  down and dropped 20 seconds after the last word, so there is no "memory saver" setting.
- **Start.** Only the menu bar item and the key are set up at launch. Windows, voice and text
  recognition are made when first used.
- **First sound.** The text is captured, spoken and lined up while the key is still down;
  letting go only opens the gate.
- **Code.** No updater, no network, no voice picker, no second program, no theme system.
