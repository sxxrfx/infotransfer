# Waiting costs next to nothing

While nothing is read, one small program waits for the key. The voice and the windows leave the memory by themselves.

## Sub-features

- `waiting-small` uses less than 8 MB after opening.
- `waiting-idle` uses no processor time.
- `waiting-after` is small again 20 seconds after a reading.
- `waiting-wakes` is ready for the next reading all the same.

## How to get to it (user POV)

- Nothing to do. Activity Monitor shows it.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Look.** Run `$D it state`. `memory_mb` is below 8 and `window_pid` is 0.
- **Read and wait.** Run `$D it read Hello.`, wait 25 s, and look again. `voice_in_memory` is `false`.
- **All of it.** Run `$D prove waiting`. The log and the pictures are in `target/proof/waiting`.

## Gotchas

- Asking for `state` uses processor time itself. Measure with `ps -o cputime= -p <pid>` before and after a rest without questions.
