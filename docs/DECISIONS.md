# Decisions

**Two programs, one app.** The core waits for the key, finds the text, speaks and answers the
command line. It has no windows, so it doesn't load AppKit, which alone takes 12 MB. The window program
starts when the key goes down and ends when there is nothing left to show. The core never waits for it:
the sound comes first and the bar up to a tenth of a second later. When the window program crashes, the
voice goes on and a new one is started. One that hangs holds nothing up, and is replaced after 3 seconds
when a window is wanted.

**Languages.** Rust for the core. Swift for the windows and for reading pictures. Two crates only,
`serde` and `serde_json`.

**The picture in the menu bar comes and goes.** macOS lets only a program with AppKit put one there.
It is shown while something is read. Opening the app again shows the settings, where the picture can be
made to stay.

**The voice runs on our own code.** The old app shipped a general speech runtime of 33 MB. The
arithmetic this one voice needs is written out in `voice.rs` and `math.rs` on Apple's
Accelerate. The result differs from the original by less than can be heard (70 dB below the
voice).

**Pronunciation is learned, not looked up.** A small letter network gets most words right; only
the words it gets wrong are stored. That is 1 MB for 179,000 words and needs no eSpeak, which
is GPL.

**Straight to the sound device.** `player.rs` asks the sound device for 16 samples at a time, a third of
a millisecond. Apple's usual way (AudioToolbox) puts a converter in between that takes 1 MB and has to be
waited for. The doubling from 24 to 48 kHz is ours.

**Nothing waits in memory.** The voice is loaded while the key is down and dropped 20 seconds
after the last word. It is stored in four parts, so that four threads can open it. Blocks of 256 KB and
more bypass the usual allocator, which would keep them.

**Say "reading" only when there is sound.** The state comes from what the sound output has
really taken, never from what was asked. If the output does not ask for sound, it is opened
once more, and then the user is told. An output that does not even start is given up after 5 seconds.

**A tap is silent first and asks later.** A tap can mean "pause" or "read this instead", and only the app
in front knows what is selected. It may take long to answer, or hang. So the voice stops at once, and the
answer decides what comes next.

**Every reading has a number.** Orders to the voice thread carry it and are sent under one lock. What
belongs to an older number is thrown away. That is how a late picture, a late page or a sound output that
wakes up late can't start anything after Escape. A command takes its number before it looks for its text,
so a slow one can't talk over a newer one, and Escape or a pause ends it. `verify-order-of-events` in `.claude/skills` checks this
in every order of events.

**One copy runs.** The first one locks `running.lock` in the settings folder. The next one asks it to show
its settings, and ends. The core also takes the app's place in macOS's list of running apps; otherwise
macOS gives it to the window program and starts a second core once that has ended. The call for this,
`GetCurrentProcess`, is an old one. Its replacement is in AppKit. If a later macOS drops it, the app
still works, and the lock still leaves one copy.

**Reading starts with the paragraph; the page is found afterwards.** So a tap is never slowed
down by a long page, and "more" still works a moment later.

**Reading from pictures is a program of its own.** `Sight` runs for one look and ends. Apple's
text recognition needs over 80 MB, and all of it is gone when the program ends. It ends itself after
20 seconds if macOS never gives a picture, and the user is told that the picture could not be read.

**A quick look when macOS is not ready.** Apple's accurate recognition uses a model that macOS prepares for the
first look. That takes 5 seconds, or up to 70 on a busy Mac, so it is done during the first launch. When the
disk is nearly full, macOS throws the prepared model away, wherever it is kept, and the next look has to wait again.
Apple's quick way needs no model, but it got 5 % of the words wrong on a Retina screen and 8 % on others, against less
than 1 %. So a box waits 6 seconds for the accurate way, which is enough on a quiet Mac, and then takes the
quick one. While the model is still being prepared, further boxes are read the quick way at once. The picture is enlarged for
it, because without that it got 38 % wrong on a screen without Retina.

**The helper takes the picture and ends.** It hands the picture to a second run of itself, which reads it.
macOS gives nobody else a picture while a program that took one is still running, so a helper that stayed to prepare the
model would block the next box. The picture goes through memory and is never written to the disk.

**Asking for the permission again.** macOS can say for a minute that InfoTransfer may not see text, although the user
allowed it. It happened while macOS made its list of apps again, which it also does after an update. It does not
announce that it was wrong, so without the answer yes the app asks again every 3 seconds. Before, the key stayed dead until the app was opened anew.

**Closing the sound before the end.** macOS normally ends the sound of a program that ends. On 26 December its sound service
stopped doing so, for its own player too. The sound of 40 ended test copies ran on, took more than four processor cores and
kept the Mac awake until the service was started anew. So quitting now closes the sound output first and waits up to a second for
it. After a crash nothing can do that.

**Scrolling and the marks in a picture.** The letters of a picture have no link to the app they came from, so the marks go when the text may
have moved. That is when the window with the text is scrolled, or any window while the picture is still being read. Scrolling
somewhere else leaves the marks where they are.

**System keys only while they mean something.** Escape and the arrows belong to InfoTransfer
only while it reads or the key is held.

**The start asks macOS two things at once.** Whether the app may see text (10 ms) and the first contact with
the window server (11 ms) are on threads of their own. The reading key is heard as soon as both are there.
What takes Escape and the arrows is made right after, about 13 ms later, before anybody could need it.

**`cua-driver` is not inside the app.** Its 56 MB are six times the app. `drive on` starts the
copy installed on this Mac.

**Full colour for a first launch and a result, a calm panel beside your work.** The first launch and the end of its practice are
the only moments when InfoTransfer has the whole attention, so only they get coloured tiles and large type. The bar, the marks
and the settings are a dark or light panel with one accent.

**One colour, one meaning.** Indigo is InfoTransfer, lime is what is heard, and the pink petals are Sakura and carry nothing
that has to be read. In the settings the words that can be changed are underlined as well as coloured. The accent
is indigo in light and lilac in dark, because indigo on black cannot be read (1.8 to 1).

**The marks are a middle violet, laid thinly over the text.** They sit on pages whose colours nobody knows. At 42 %, black text on
white and white text on black both keep a contrast of about 8.5 to 1. Lime, the colour for what is heard, would leave 5.9.

**A practice ends with what was measured.** The tile that comes up shows the time from letting go of the key to the first sound and how long
Heart took for each word. The core measured both while it read. If the Mac was busy, the number is a bad one, and it is shown all the same.

**Motion once, and never while reading.** A step of the first launch comes in the first time it is seen. The bar, the marks and
the settings are used many times a day and are simply there. The moving picture plays twice and rests; under the result it is gone.
With "Reduce motion" in macOS nothing moves.

**An empty toolbar in the first launch.** The picture lies 8 points inside the window. Without a toolbar macOS puts the window's three buttons
across its corner.

**The reading knows where its text ends.** The end used to be sent to the window's picture of the reading. A short text that was finished
while the key was still down then never ended: the bar said "Reading" for ever, with nothing left to say. Now the reading itself keeps its end,
and a pause or "go on" that was meant for the one before is ignored until the key is up.

**Tests make no sound at all.** With `INFOTRANSFER_SILENT=1` the core counts its samples in the rhythm of a real output and drops them. Playing
at volume zero, as the tests did before, still opens the Mac's sound output.

**Left out on purpose:** updater and any network code, volume, a choice of voices, a pause
between sentences, automatic scrolling, a menu, an Edit menu (macOS adds 40 MB of writing tools
to an app that has one).

**Its own name and folder.** `InfoTransfer 2` keeps its settings in
`~/Library/Application Support/InfoTransfer 2`. On its first start it reads the old app's
settings once, to take over speed and taught words, and changes nothing there.
