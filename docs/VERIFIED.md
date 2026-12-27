# What was checked

On 27 December 2026, on a MacBook Air M4 with macOS 27.4. One command proves all of it again, `./check`, and skips what
has not changed since it passed. Nothing of it can be seen or heard.

| Part | What it is | Result |
|---|---|---|
| `core` | the whole core on a pretend Mac, with 130 random users who do 30 things each, and how text and time are worked out | 116 and 16 tests pass |
| `clippy` | the lints of Rust | nothing to say |
| `windows` | the windows from the inside: every control pressed, all texts looked at for being cut off | 25 tests pass |
| `app` | the built app on the real Mac, with copies that have a data folder of their own | 43 of 43 promises kept |
| `order` | two TLA+ models in every order of events | both hold, and each breaks without any one of its 12 guards |

[PROMISES.md](PROMISES.md) has the 25 features and what shows each of them.

## How long the tests take

The old numbers are from commit `8f951f2` on 26 December, all of its tests one after the other, on a busy Mac.

| | Before | Now | Load of the Mac now |
|---|---|---|---|
| All tests, nothing changed | 443 s | 0.4 s | 16 |
| All tests after a small change | 368 s | 23 s | 3 to 4 |
| All tests from nothing | 497 s | 248 s | 7 to 16 |
| Checks on GitHub, `core` and `windows` | there were none | 35 s, and 82 s when `heart` or a library changed | |

What is left of them:

- **Nothing changed:** looking whether anything has. The tool that knows it, `mission once`, is not part of this
  repository. Without it `./check` proves everything each time.
- **A small change** in the core: building takes about 5 s and the built app 8 s, of which 6 are spent watching that it does nothing
  while it waits. For the rest it waited until nobody had touched the Mac for 5 seconds, because for a moment it takes
  Escape. It now waits for two minutes without a touch, gives Escape back the moment somebody comes, and tries again then.
- **From nothing:** the two models alone take 162 s. The builds of the other parts wait for each other, to leave the Mac
  some room.
- **On GitHub:** getting the Mac ready and the stored builds takes 13 s, building and testing 22 s. The tests of the core run for
  3 of these.

## Planted faults

Twenty faults were put into the code, one at a time. "Not compared" means that neither the old unit tests nor the old tests
of the app found it, or that they hung, and that the old checks that click through the app were left out, because the Mac
was in use. A test counts only when it failed three times with the fault and not without it.

| Fault | New tests | Old tests |
|---|---|---|
| A tap does not silence at once | `core` | app tests |
| "More" has the wrong key with Fn | `core` | not compared |
| Escape is taken when there is nothing to stop | missed at first, now `core` | app tests |
| A stop does not end what is on its way | `core` | unit tests |
| The silence between paragraphs is half as long | `core` | unit tests |
| A text that is too long is not refused | `core` | app tests |
| It goes on one part too early | missed at first, now `core` | missed |
| A damaged settings file is not kept | `core` | unit tests |
| Values out of range are kept | `core` | unit tests |
| Everybody can open the folder | `app` | not compared |
| Two copies run at once | `core` | unit tests |
| Passwords are read | `core` | not compared |
| What a password manager copied is read | `windows` | click-through |
| Lines of a picture are joined without a space | `app` | not compared |
| The bar offers to correct a word at the wrong size | `windows` | click-through |
| The arrow keys move a slider the wrong way | `windows` | missed |
| Long headings are not headings | missed at first, now `core` | missed |
| A number is said wrongly | `core` | unit tests |
| A wrong command ends with 0 | `app` | not compared |
| The window program never goes | `core` | app tests |

The new tests find 20 of 20, three of them only since each got a test of its own. The old ones found 12, missed 3, and 5
could not be compared.

## What the new tests found in the app

Eight faults, all repaired: half of the taken keys reached the app in front; words in a drawn box never lit up; a setting
could get lost when the app was quit right after the welcome; a sound output that died twice in one reading was given up
on; each empty paragraph added a pause; a waiting tap could start the speech again after a pause; "Remove" kept a word
whose spelling was being typed; "Start with" was cut off in the welcome.

## Not proven

The end of [PROMISES.md](PROMISES.md) lists what would be seen or heard, or needs a person. Besides that:

- A real sound output that dies, and a Mac that really sleeps. The pretend Mac does both.
- A page that takes longer than about 1.2 seconds to answer. The app then says that there is no text, and the next tap
  reads it. A page that answers sooner is read the moment it does, and an app that answers at once is not asked twice.
- The built app on GitHub. Its Macs give no program the right to see text or the screen, so the
  workflow there runs `core` and `windows` only.

## Escape always silences it, and it never says "reading" without sound

`verify-order-of-events` checks two TLA+ models in every order of events: the key, the voice, the sound output, slow
wishes, boxes, and the window program starting, ending or crashing (1,072,317 states), and copies opened and closed at
once (1,398 states). The real core passes 130 random users who do 30 things each.

## Two reviewers, on 26 December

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
| The voice leaves in a long pause | ten seconds of finished sound stay, so going on needs no voice | `a_long_pause_lets_the_voice_and_the_speakers_go`, and random users who pause that long |
| The copy of the settings is written first | at any moment one of the two files is whole | `a_power_cut_at_any_step_leaves_good_settings` |
| Readings are numbered by turn | a turn is counted up at every start and stop, and never back | `a_stop_beats_a_change_of_size_that_is_under_way`, and random users |
| Commands take a number before they look | the number is compared under the lock that Escape takes | the model, with `WishesNumbered` taken away it breaks |
| The start asks macOS two things at once, and makes the tap for Escape 13 ms after the one for the key | that tap has nothing to take before the first reading, and looks whether there is something when it is made | macOS's own list of taps, waiting, reading and afterwards |
| Whether the app may see the screen is asked when a window opens, not at every change | only the settings show it | `settings_that_open_by_themselves_know_what_is_allowed` |
| When macOS does not have its model ready, a picture is read the quick way | the accurate way is asked first and has 6 seconds, so a prepared Mac gets the same text as before | `picture-unready` in the built app |
| The helper hands its picture to a second run of itself | the app waits for the end of the answer, not of the program, and nothing else of the helper is used | `nobody_waits_for_what_the_helper_does_after_its_answer` |
| The reading keeps its own end, and a held one ignores pauses | the end is set under the lock that orders take, and is compared with what the output has really taken | random users, and the model with `EndIsItsOwn`, `PrepareInTime` and `PreparedIsApart`, which breaks without any of them |
| Silent copies count their sound | they ask for as many samples at the same times as a speaker, through the same code | `src/player.rs`, and macOS's list of open sound outputs during the tests |
| The new look | layout, names and keys of all controls stay; colours and sizes changed | `tests/windows`, and all windows looked at in four sizes, dark and light, with very long names |
| Entrances in the first launch | the real text and numbers are there from the first frame, for VoiceOver and commands | `welcome-practice`, and reading timed with and without motion |
| The window with the picture is known from the moment the box is drawn | before, any window counted; now fewer scrolls take the marks away, and those over the picture still do | `a_picture_that_was_scrolled_meanwhile_is_read_without_marks`, and the question put for places in and beside the picture's window on two displays |
| A word with a dash is a command | macOS gives an app that it opens no words at all, seen with a small app that writes them down; `--login` is still asked first | `terminal_words_become_commands`, and `cli-help` |
| The toolbar in the first launch | it is empty, and only that window has it | "the welcome goes through its steps and ends" |
| A window program that hangs is replaced | the voice never waits for it | `a_hanging_window_program_holds_nothing_up_and_is_replaced` |
