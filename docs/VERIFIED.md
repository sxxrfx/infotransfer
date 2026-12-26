# What was checked

Commit `b90b95f`, the release build, on 26 December 2026, on a MacBook Air M4 with macOS 27.4.

## Every feature, in the built app

`drive.py prove` opens the built app hidden and silent, with a data folder of its own, and does what a
user does: taps, points, draws a box, clicks through the settings. All 25 features work: 90 things
proven, 0 failed. The log and the pictures of each are made again by

```sh
python3 .claude/skills/verify-infotransfer/drive.py prove
```

**Not proven,** because it needs a person or would change this Mac:

- A real press of the key. The hidden copies are told that the key was pressed. That macOS gives the app the key, and
  Escape and clicks only while it reads, was read from macOS's own list.
- That it sounds right to the ear. The hidden copies make the sound and count it, and open no sound output.
- Pausing when the Mac sleeps or locks.
- Turning on "Open when I log in", clicking the picture in the menu bar, and "Open the list" in System Settings.
- A real sound output that dies. A pretend one does, in `src/reader/tests.rs`.

## Escape always silences it, and it never says "reading" without sound

`verify-order-of-events` checks two TLA+ models in every order of events: the key, the voice, the sound
output, slow wishes, boxes, and the window program starting, ending or crashing (1,189,443 states), and
copies opened and closed at once (1,398 states). Both hold. Taking away any one of the 11 guards breaks a
promise. The real reader also passes 96 random users who do 40 things each.

## Two reviewers

Each got the code and what it is for, and no opinion. Only what a command could show counted, and every
command was run again here. All were fixed at the cause, with a test that failed first.

| | Reported | Shown again | Dropped |
|---|---|---|---|
| Opus | 11 | 11 | 0 |
| Fable | 4 | 4, one of them the same as from Opus | 0 |

- Shouted words with an apostrophe, such as "OK'd", ended the app.
- The key could stay taken after it was turned off.
- A settings file that could not be opened was lost, and the good copy missed the last change.
- A command that took long to find its text could start after Escape or over something newer. So could a drawn box.
- The page of a stopped reading could be taken for that of the next one.
- Words could light up in a text that was not being read.
- A window program that hung held up quitting and the next window.
- A text that was too long gave the wrong message.
- A long pause kept the voice in memory and the processor awake.

Driving the app found more: 290 ms before the first sound in apps that don't say where their focus is
(15 ms now), "There is no text in that box" when macOS had only been slow, a list of words that did not
follow the typing, and sliders that Voice Control could not move. Looking at what the last changes could break found one
more: settings opened from the menu bar said that pictures were not allowed when they were. Driving the last build on a busy Mac
with a nearly full disk found another: macOS had thrown away its model for text recognition, and boxes ended in "The picture
could not be read." Now the first is read within 7 seconds and the next ones at once. The first repair of this read "a]1" for "all" and
blocked the next box while macOS prepared; driving it again showed both.

On 26 December, in the order they were found:

- macOS said for a moment that the app may not see text, and the key stayed dead until the app was opened anew.
- Scrolling in some other window took away the marks in a picture.
- Quitting left the sound to macOS, which had stopped ending it. The sound of 40 ended test copies ran on.
- A short text that was finished while the key was still down never ended. The new result of the practice showed it.
- With that repaired, the stricter model found two more: a pause for the reading before could hold the new one, and a "go on" that came
  late could let prepared sound out after Escape.
- The window's three buttons lay across the corner of the picture in the first launch. No picture showed it, because they
  were taken without the frame of the window; now they are taken with it.
- Scrolling any window while a picture was being read cost the picture its marks. The last run of the driver showed it, most likely because
  someone used the Mac meanwhile. Now only the window with the picture counts.
- The voice was missing in the repository, so nobody else could build the app. It is there now, and a fresh clone was built from it.
- `--help` in a terminal opened the app. Now any word after the program's name is a command, and `--help` and `-h` mean `help`.

## What the last fixes could have broken

| Change | Safe because | Shown by |
|---|---|---|
| The voice leaves in a long pause | ten seconds of finished sound stay, so going on needs no voice | the feature "Pause and go on", and random users who pause that long |
| The copy of the settings is written first | at any moment one of the two files is whole | a save that is cut short at each step, in `src/settings.rs` |
| Readings are numbered by turn | a turn is counted up at every start and stop, and never back | `a_page_that_belongs_to_a_stopped_reading_is_late_for_the_next_one` |
| Commands take a number before they look | the number is compared under the lock that Escape takes | the model, with `WishesNumbered` taken away it breaks |
| The start asks macOS two things at once, and makes the tap for Escape 13 ms after the one for the key | that tap has nothing to take before the first reading, and looks whether there is something when it is made | macOS's own list of taps, waiting, reading and afterwards |
| Whether the app may see the screen is asked when a window opens, not at every change | only the settings show it | `settings_that_open_by_themselves_know_what_is_allowed` |
| When macOS does not have its model ready, a picture is read the quick way | the accurate way is asked first and has 6 seconds, so a prepared Mac gets the same text as before | `a_picture_is_read_while_macos_prepares_for_the_one_before`, and `box-unprepared` on a real screen |
| The helper hands its picture to a second run of itself | the app waits for the end of the answer, not of the program, and nothing else of the helper is used | `the_answer_to_a_picture_does_not_wait_for_what_the_helper_does_next`, and all boxes on a real screen |
| The reading keeps its own end, and a held one ignores pauses | the end is set under the lock that orders take, and is compared with what the output has really taken | three tests in `src/reader/tests.rs`, and the model with `EndIsItsOwn`, `PrepareInTime` and `PreparedIsApart`, which breaks without any of them |
| Silent copies count their sound | they ask for as many samples at the same times as a speaker, through the same code | `src/player.rs`, and macOS's list of open sound outputs during the tests |
| The new look | layout, names and keys of all controls stay; colours and sizes changed | every feature driven again, and all windows looked at in four sizes, dark and light, with very long names |
| Entrances in the first launch | the real text and numbers are there from the first frame, for VoiceOver and commands | `first-launch`, and reading timed with and without motion |
| The window with the picture is known from the moment the box is drawn | before, any window counted; now fewer scrolls take the marks away, and those over the picture still do | `a_picture_that_was_scrolled_meanwhile_is_read_without_marks`, and the question put for places in and beside the picture's window on two displays |
| A word with a dash is a command | macOS gives an app that it opens no words at all, seen with a small app that writes them down; `--login` is still asked first | `a_word_with_a_dash_never_opens_the_app`, and `cli-help` |
| The toolbar in the first launch | it is empty, and only that window has it | the buttons pressed again on the new build |
| A window program that hangs is replaced | the voice never waits for it | `a_hanging_window_program_holds_nothing_up` |

## New tests, not finished

On 27 December 2026, on branch `v2`. Everything above was checked with the old tests. This is where the new ones stand.

| What | State |
| --- | --- |
| The core on a pretend Mac, `src/tests` | 110 of 110 pass. They run for 2 to 4 seconds, without the build |
| Text and time, `heart` | 16 of 16 pass |
| The windows from the inside, `tests/windows` | 25 of 25 pass |
| The built app on the real Mac, `tests/app.py` | **not proven**: it has not passed yet. The screen was locked, and macOS then shows no app's text or controls |

The old set took 443 seconds with nothing changed and 497 seconds from nothing, on a busy computer. There is no
number for the whole new set, because it has not run as a whole.

The new tests found eight faults, and all are repaired: half of the taken keys reached the app in front; words in a drawn
box never lit up; a setting could get lost when the app was quit right after the welcome; a sound output that died twice
in one reading was given up on; each empty paragraph added a pause; a waiting tap could start the speech again after a
pause; "Remove" kept a word whose spelling was being typed; "Start with" was cut off in the welcome.

**Left to do, in this order:**

1. Run `in-front -- python3 tests/app.py` with the screen unlocked, and repair what fails. Look whether its extra
   display, "Agent Desktop", is gone afterwards: once it stayed after its program had ended, while the screen was locked.
2. Compare what it proves with the 25 features of `drive.py`. Only when nothing is missing, remove `drive.py prove` and `tests/app.rs`.
3. Write the list of promises, `docs/PROMISES.md`, which `tests/app.py` already looks for.
4. One command for all tests, `./check`, that runs the parts at the same time and skips what has not changed.
5. Plant at most 20 faults and see that the new tests find each that the old ones find.
6. A small GitHub workflow with the tests that need no screen.
7. Measure the new set: from nothing, with nothing changed, after a small change, and on GitHub.
