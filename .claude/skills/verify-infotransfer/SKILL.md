---
name: verify-infotransfer
description: Proves that the built InfoTransfer, a Mac app that reads selected text aloud, works the way a user uses it, through its command line, its key and cua-driver, hidden and silent. Use after a change to the app to prove that a feature works, to take pictures of its windows, or to see what a release build does before it is given to anyone.
---

# Prove InfoTransfer

InfoTransfer is two programs in one app. The core (`src/`, Rust) waits for the key, reads and speaks. The window program (`app/`, Swift) runs only while there is something to show.

```sh
./check                      # everything that changed since it was last proven, all parts at the same time
./check --fresh              # everything
./check core windows         # only these; the others are app and order
python3 tests/app.py release # the build that users get, after `sh app/build.sh`
```

[docs/PROMISES.md](../../../docs/PROMISES.md) lists each feature and what shows it. Logic belongs in the core's tests (`src/tests`, on a pretend Mac), looks and controls in `tests/windows`, and only what a real Mac has to show in `tests/app.py`.

## Drive it by hand

```sh
sh app/build.sh quick && mkdir -p target/hand/a && cd target/hand
echo '{"welcomed": true}' > a/settings.json
export INFOTRANSFER_HOME=a INFOTRANSFER_UNSEEN=1 INFOTRANSFER_SILENT=1 INFOTRANSFER_STILL=1
app="../quick/InfoTransfer 2.app/Contents/MacOS/InfoTransfer"
"$app" &
../page text select=2 &      # prints its process number; tests/app.py builds it
"$app" key tap pid=<that number>
"$app" state
"$app" screenshot path=$PWD/bar.png window=bar look=dark
"$app" help                  # all commands
"$app" quit
```

Without those four variables it is the user's app: it shows itself, plays sound and takes the reading key.

## Evidence

- `target/proof/log.txt` has each step, the app's answer, and `PROVEN` or `BROKEN` with the reason. The pictures are beside it. Look at them; that a file exists proves nothing.
- The sound is made and counted, and played nowhere. Whether the reading is good to listen to needs a person.

## Rules

- Read only made-up pages. Never the user's windows, selection, clipboard or screen.
- Give `pid=` with every `key tap`, `key down`, `read-selection` and `read-point`. A hidden copy refuses without it, because it would look at the user's windows.
- Nothing may be seen: a page is transparent, far outside of every screen, or `below` the wallpaper. No extra display; it changes the user's own.
- Nothing can be driven while the screen is locked. Wait for the user; never unlock it.
- When a step fails, repair the app or the step. Do not make the check weaker.
- Changes to threads, orders or stopping need the skill `verify-order-of-events` as well.
