# The first launch

A new user gets one window with three steps: allow, choose, try.

## Sub-features

- `welcome-opens` opens by itself the first time.
- `welcome-sentence` changes settings in step 2.
- `welcome-practice` reads the practice sentence in step 3 with a real tap.
- `welcome-result` shows the wait for the first sound and the length of every word when the sentence is over.
- `welcome-once` stays closed the next time.

## How to get to it (user POV)

- Open the app for the first time.
- Open the settings and choose `First launch`.
- Run `it show welcome <step>`.

## Driving it with drive.py

Preconditions:

- `$D start '{}'` has opened a copy with nothing in its folder but empty settings, so it is new.

- **Look.** `state` has `window` `welcome` and `step` 1.
- **Go on.** Run `$D click Continue`. `step` is 2. The underlined words work as in the settings.
- **Practise.** Run `$D click Continue` and `$D it key tap pid=<window_pid of state>`. The practice sentence is read and marked.
- **Result.** When the sentence is over, `state` has `practised` with `first_sound_ms` and `words`, and the tile on the left shows both.
- **Finish.** Run `$D click Done`. `settings.welcomed` is `true`.
- **All of it.** Run `$D prove first-launch`. The log and the pictures are in `target/proof/first-launch`.

## Gotchas

- The moving picture on the left is drawn over and over while the window is open, so this is the most memory the app ever uses.
