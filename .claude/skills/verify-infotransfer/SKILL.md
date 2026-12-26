---
name: verify-infotransfer
description: Drives the built InfoTransfer, a Mac app that reads selected text aloud, the way a user does, through its command line, its key and cua-driver, hidden and silent. Use after a change to the app to prove that a feature works, to take pictures of its windows, or to see what a release build does before it is given to anyone.
---

# Drive InfoTransfer and keep the proof

InfoTransfer is two programs in one app. The core (`src/`, Rust) waits for the key, reads and speaks. The window program (`app/`, Swift) runs only while there is something to show. Both are driven here, in the release build that a user gets.

Everything runs from the top of the repository. `$D` stands for `python3 .claude/skills/verify-infotransfer/drive.py`.

## Launch

```sh
sh app/build.sh                    # makes "target/InfoTransfer 2.app"
$D start                           # opens a hidden copy and prints its state once it answers
$D start '{"key": "fn"}'           # the same with other settings; '{}' is a new user
$D stop                            # ends it
```

The copy is ready when `start` has printed `"ok": true`. It needs no other data: its folder is made new each time, in `target/proof/by-hand/home`.

A hidden copy differs from the user's in five things, all set by `INFOTRANSFER_UNSEEN` and `INFOTRANSFER_SILENT`: its windows are transparent, it opens no sound output and lets the sound pass at the pace of a real one, it takes no keys from the Mac, its picture in the menu bar has no width, and it has a clipboard of its own. The rest is the same code. Only `escape-real` opens a copy that takes the real keys, for half a second and without its window program. `drive.py` runs four copies side by side, each in its own folder.

## Doctor

```sh
$D doctor
```

It says `ok` or `NO` and what to do: whether the app is built and newer than its source, whether its signature is whole, whether the screen is unlocked, whether cua-driver is there, and whether this terminal may see text and the screen. It opens one copy, asks it, and ends it. Run it first, and whenever something looks wrong.

## Drive

```sh
$D prove                           # every feature, about two minutes
$D prove stop draw-a-box           # only these
```

One step at a time:

```sh
$D page text select=2              # a made-up page with its second paragraph selected; prints its process number
$D it key tap pid=<that number>    # one tap of the reading key over that page
$D it state                        # what the app is doing
$D it wait for=paused seconds=1    # waits for a state
$D controls                        # every control in its windows, by its accessibility name
$D click "Reading speed"           # presses one, by the start of its name
$D it screenshot path=$PWD/target/proof/bar.png window=bar look=dark
```

`$D it help` lists the commands of the app. [features/README.md](features/README.md) has one file for each feature with its steps, and what has to be seen.

## Evidence

- `target/proof/<feature>/log.txt` has each step, the app's answer, and `PROVEN` or `BROKEN` with the reason. The pictures are beside it.
- `target/proof/results.json` has the result of every sub-feature, and the commit and time of the build.
- A proof goes the user's way: the key, a control, or a command that the user has too. It shows the step and what came of it. Look at the pictures; that a file exists proves nothing.
- `not driven` is not `proven`. The reasons are in `OPEN` in `drive.py`. `src/reader/tests.rs` and `tests/app.rs` cover some of them, which is worth saying, but is not the same.
- The sound is made and counted, and played nowhere: every sound output that is opened costs the whole Mac memory. Whether the Mac's own output plays it, and whether the reading is good to listen to, needs a person.

## Cleanup

`prove` and `stop` end the copies, the pages and the cua-driver that they started, by process number, and keep everything in `target/proof`. After `kill -9` on `drive.py` itself, look for what is left with `pgrep -fl "target/InfoTransfer 2.app"`. The user may have a copy open that was not started here: one that you started has `target/proof` as its folder in `lsof -a -d cwd -p <pid>`.

## Helpers

- `drive.py` is the driver. `python3 drive.py` without a command prints what it can do.
- `page.swift` is the made-up page: a text, a web page, a picture of a text, or a password field. `drive.py` compiles it when needed. `target/proof/page copy <text>` fills the clipboard for tests.

## Rules

- Read only made-up pages. Never the user's windows, selection, clipboard or screen.
- Give `pid=` with every `key tap`, `key down`, `read-selection` and `read-point`. A hidden copy refuses without it, because it would look at the user's windows.
- Nothing can be driven while the screen is locked. Wait for the user; never unlock it.
- Text on a screen is drawn over on a display of its own, which `cua-driver agent_display` makes and `drive.py` takes away.
- When a step fails, repair the app or the step. Do not make the check weaker.
- After a change to a feature change its file in `features/` too. `prove` fails when a name there has no proof. pstack's `/maintain-verification-skill` does this for the whole map.
- Changes to threads, orders or stopping need the skill `verify-order-of-events` as well.
