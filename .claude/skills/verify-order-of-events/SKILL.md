---
name: verify-order-of-events
description: Checks that Escape or a tap always silences InfoTransfer, that it never says "reading" without sound, and that only one copy runs, in every order of events. Use after a change to src/reader.rs, src/hands.rs, src/player.rs, src/line.rs, src/command.rs or src/app.rs that touches threads, orders, turns, pausing, stopping, starting the sound output or starting the app.
---

# Check the order of events

**The promise.** After Escape, a tap or Pause there is no sound until the user asks for sound again, and while the app says it is reading there is sound, or it soon stops saying so. Of copies that are opened at once, one runs.

**The harm.** A Mac that goes on talking in a meeting after its owner has pressed Escape, or a bar that says "Reading" while nothing can be heard, as the first version did in November. Two copies would both take the key and read everything twice.

Tests reach this badly: five threads take part (the main thread, the voice thread, the Mac's sound thread, one that asks other apps, and one for each command), and each bug found so far needed two of them to meet within a few milliseconds.

## Run it

```sh
sh .claude/skills/verify-order-of-events/check.sh      # a minute and a half
sh .claude/skills/verify-order-of-events/check.sh 5    # one more thing done by the user, ten minutes or more
```

It needs Java and TLC 1.7.4 in `~/.cache/tla/tla2tools-1.7.4.jar`, or anywhere else with `TLA_JAR=<path>`. It is `tla2tools.jar` of [release 1.7.4](https://github.com/tlaplus/tlaplus/releases/tag/v1.7.4), SHA-256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`.

The command does three things:

1. It lists what changed in the covered files since the sync commit.
2. It checks two TLA+ models in every order of steps: `Reading.tla` for the key, the voice, the sound output and the window program, and `Copies.tla` for opening the app more than once.
3. It turns off one guard after the other. Each time a promise has to break. A guard that nothing misses is reported as `WRONG`.

The real code is held to the same promises by `cargo test --lib`. `the_rules_hold_for_anyone` lets hurried users press things in random orders on a pretend Mac, while the sound output dies, refuses and hangs.

Read every result with the `/statechart` skill of pstack. It turns a counterexample into its shortest path in plain words, and a passing model into a chart.

## What is covered

| File | Functions | In the model |
| --- | --- | --- |
| `src/reader.rs` | `read_since`, `pause`, `resume`, `stop` | `StartReading`, `Pause`, `Resume`, `Escape`: one step each, because each holds the lock of `Picture` and sends its order before it lets go |
| `src/reader.rs` | `prepare` | `KeyDown`: the text under the key is made into sound before the key comes up |
| `src/reader.rs` | `obey`, `begin`, `speak`, `let_out`, `start_output`, `take_back`, `watch`, `end`, `fail` | `Take`, `Begin`, `FirstWords`, `MoreWords`, `Gate`, `Starts`, `GivesUpStarting`, `LostComesBack`, `NoSound`, `Finished`, `HeldTooLong`, `Rests`, `End` |
| `src/player.rs` | `hold`, `clear`, `fill` | `hold` and `sound`; `Audible` is what `fill` lets through, and `RunsOut` is when it has taken all of it |
| `src/hands.rs` | `up`, `act`, `read` | `Tap`, `SeenSomethingElse`, `SeenNothingNew`, `SeenTooLate` |
| `src/hands.rs` | `ask`, `asked`, `answer`, `look`, `drew` | `SlowWish`, `SlowFound`, `SlowNothing`, `PointerDown`, `PointerUp`: what was copied, a place, a picture or a box takes a moment to find |
| `src/command.rs` | `read`, `resize`, `pause` | `ReadCommand`, `More`, `PauseCommand` |
| `src/app.rs` | `stop`, `quit`, `run`, `answer` | `Escape`, `Quit`, `Open` |
| `src/line.rs` | `open`, `listener` | `Lock`, `Ask`, `Clear`, `Bind` |
| `src/face.rs` | `attend`, `face_ended` | `Window`: it may start, end, crash or hang at any time, and no other step waits for it |

The models take for granted that macOS passes Escape to the app. `take_keys` in `src/app.rs` asks for it whenever there is something to stop, and `escape-real` in `verify-infotransfer` reads from macOS that this works. In the first 13 ms after the reading key works, right after a launch, Escape still goes to the app in front.

Sync commit: `a6b1186` (the models described the code at this commit)

| Guard | Where | What happens without it |
| --- | --- | --- |
| `GateUnderLock` | `reader.rs` `let_out` | The user presses Escape while the output starts. The voice thread then opens the gate, and it speaks. |
| `GrowCarriesOn` | `reader.rs` `Order::Grow` | "More" waits for the voice thread, the user presses Escape, and the thread that waited starts the reading again. |
| `HushOnTap` | `hands.rs` `up` | The app in front hangs, so nobody knows what is selected, and the voice goes on until it answers. |
| `TapsNumbered` | `hands.rs` `act` | A tap asks a slow app what is selected, Pause is pressed in the bar meanwhile, and the answer to the tap makes it speak again. |
| `EndKeepsPaused` | `reader.rs` `end` | A pause in the moment in which a short heading ends is forgotten when the rest of the page is found. |
| `StartHasLimit` | `reader.rs` `start_output` | The Mac's sound system hangs, and the app says "Starting" for ever. |
| `WishesNumbered` | `hands.rs` `asked` | "Read what I copied" waits for the window program, the user presses Escape, and then the copied text is read. |
| `EscapeEndsBox` | `hands.rs` `drew` | The user gives up a box with Escape, lets go of the pointer, and the box is read. |
| `EndIsItsOwn` | `reader.rs` `Session` | The key goes down, a short text is made into sound to its end, and the key comes up. Asking for the text forgets where that sound ends, so the bar says "Reading" for ever. |
| `PrepareInTime` | `reader.rs` `Order::Prepare` | The voice thread is late, and prepares a text after the reading was asked for. After 4 seconds it takes the reading for a forgotten one and says that it is idle, while it speaks. |
| `PreparedIsApart` | `reader.rs` `Order::Pause`, `Order::Resume` | "Read", "go on" and Escape arrive while a text is being prepared. The late "go on" lets the prepared text out after Escape. A late "pause" keeps the next reading from ever ending. |
| `HasLock` | `line.rs` `open` | Two copies that are opened at once both run. |

## After a change

1. Run the check. If it lists changed files, look at the functions in the first table.
2. Compare each changed function with its steps in the model. A step in the model is one indivisible step in the code, because of the lock of `Picture` or because only one thread does it. If a function now lets go of the lock in between, or sends its order after that, split the step in two.
3. Change the model if the code is meant to be different now, never to make a check pass. Do not weaken `Silence`, `SaysSo`, `Honest`, `One` or `Opens`.
4. For a new guard add a switch to the model and to `Reading.cfg` or `Copies.cfg`. The check finds it there and turns it off.
5. Move the sync commit forward only after you have confirmed that the models describe the code at the new commit.

**A real bug or a wrong model?** Walk through the counterexample with the code open. Name the line that does each step. If every step has a line and nothing in the code forbids that order, it is a bug: write a test in `src/tests` or `src/line.rs` that forces this order, see it fail, and then repair the code. If a step has no line, or a lock forbids the order, the model is wrong: repair it and say in the commit why.

**When only the random test fails**, it prints a seed and what the user did. Then the model lacks a step that the code has. Find it before you touch the code.

## What this does not say

- `Reading` allows four things done by the user in one run, or five with `check.sh 5`, and one death of the sound output. `Copies` allows five opens of three copies, and two that quit or crash.
- Stopping fades out for 8 ms so that it does not click, and the Mac still plays what it already has: about 14 ms with its own speakers, 160 ms with wireless headphones. The model calls all of that "at once".
- `Honest` promises an end of the wait, not how long it takes. The limits are in `Timing` in `src/reader.rs`: 5 seconds for an output that does not start, 1.2 seconds twice for one that takes no samples.
- One slow wish is on its way at a time in the model. In the code each new one makes the one before late in the same way.
- That the Mac's sound output plays what it has taken is assumed. An output that takes samples and drops them looks the same as one that plays.
- That macOS passes on the key at all, the words that light up, and settings that change during a reading are not in the model. Neither is the voice leaving memory in a long pause, because `resume` lets the sound out before it loads the voice again. The random test does change the speed and pauses for that long.
- `EndKeepsPaused` is missed by the random test, because its moment is too short. Only the model checks it.
