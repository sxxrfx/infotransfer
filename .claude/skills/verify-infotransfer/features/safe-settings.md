# Settings are never lost

A damaged settings file is replaced by the last good copy, and the first version's settings are taken over once.

## Sub-features

- `safe-damaged` uses the last good copy and says so.
- `safe-kept` keeps the damaged file.
- `safe-import` takes over key, speed, silence and own words from the first version.

## How to get to it (user POV)

- Nothing to do. It happens when the app opens.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Damage it.** Change a setting, run `$D it quit`, write half a line into `target/proof/by-hand/home/settings.json`, and open the app with that folder. `notice` says that the last good copy is in use.
- **All of it.** Run `$D prove safe-settings`. The log and the pictures are in `target/proof/safe-settings`.

## Gotchas

- Every change is written to the copy first and then to the file, so the copy has the last change too.
- The first version's file is only read when the new app has no settings at all. Hidden copies look at `INFOTRANSFER_FIRST`, never at the user's.
