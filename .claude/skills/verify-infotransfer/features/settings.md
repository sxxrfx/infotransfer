# Settings

One window with one sentence. Each underlined word is a setting; choosing it shows its control. Everything counts at once and stays after a restart.

## Sub-features

- `settings-key` changes the reading key.
- `settings-begin` changes how much is read first.
- `settings-softer` turns the softer sound on and off.
- `settings-sample` reads a sample and stops it.
- `settings-stay` keeps everything after quitting.

## How to get to it (user POV)

- Open InfoTransfer again while it runs.
- Choose the picture in the menu bar while something is read.
- Run `it show settings`, or `it set <name>=<value>`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Open.** Run `$D it show settings`. `state` has `window` `settings`.
- **Change something.** Run `$D click "Reading key"` and `$D click Fn`. `settings.key` in `state` is `fn`.
- **See it.** Run `$D it screenshot path=$PWD/target/proof/settings.png window=settings look=dark`.
- **Stay.** Run `$D it quit`, open the app with the same folder, and compare `settings`.
- **All of it.** Run `$D prove settings`. The log and the pictures are in `target/proof/settings`.

## Gotchas

- `$D click` takes the start of a name. The underlined words have names such as `Reading key: right Option`.
- Speed, silence, own words, login and the menu bar have files of their own here.
