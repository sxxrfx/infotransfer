# Decisions

**Languages.** Rust for everything that thinks: text, pronunciation, voice, sound, settings,
commands. Swift for everything that must talk to macOS: windows, the key, the text of other
apps. Two crates only, `serde` and `serde_json`.

**The voice runs on our own code.** The old app shipped a general speech runtime of 33 MB. The
arithmetic this one voice needs is written out in `voice.rs` and `math.rs` on Apple's
Accelerate. The result differs from the original by less than can be heard (70 dB below the
voice).

**Pronunciation is learned, not looked up.** A small letter network gets most words right; only
the words it gets wrong are stored. That is 1 MB for 179,000 words and needs no eSpeak, which
is GPL.

**Nothing waits in memory.** The voice is loaded while the key is down and dropped 20 seconds
after the last word. Blocks of 256 KB and more bypass the usual allocator, which would keep
them.

**Say "reading" only when there is sound.** The state comes from what the sound output has
really taken, never from what was asked. If the output does not ask for sound, it is opened
once more, and then the user is told.

**Reading starts with the paragraph; the page is found afterwards.** So a tap is never slowed
down by a long page, and "more" still works a moment later.

**Reading from pictures is a program of its own.** `Sight` runs for one look and ends. Apple's
text recognition needs over 80 MB, and all of it is gone when the program ends.

**System keys only while they mean something.** Escape and the arrows belong to InfoTransfer
only while it reads or the key is held.

**`cua-driver` is not inside the app.** Its 56 MB are six times the app. `drive on` starts the
copy installed on this Mac.

**Left out on purpose:** updater and any network code, volume, a choice of voices, a pause
between sentences, automatic scrolling, a menu, an Edit menu (macOS adds 40 MB of writing tools
to an app that has one).

**Its own name and folder.** `InfoTransfer 2` keeps its settings in
`~/Library/Application Support/InfoTransfer 2`. On its first start it reads the old app's
settings once, to take over speed and taught words, and changes nothing there.
