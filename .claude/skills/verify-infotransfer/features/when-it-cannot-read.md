# When it cannot read

When something cannot be read, the app says why in one sentence, and never claims to be reading.

## Sub-features

- `cannot-empty` says that there is no text.
- `cannot-language` says that Heart can only read English.
- `cannot-long` says that a text is too long.
- `cannot-goes-away` takes the sentence away with the next reading.
- `cannot-no-sound` says that no sound is coming out.

## How to get to it (user POV)

- Read something that has no English words, or far too many.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Another language.** Run `$D it read こんにちは。`. `notice` says that Heart can only read English, and `status` is `idle`.
- **Then something else.** Run `$D it read Hello.`. `notice` is empty.
- **All of it.** Run `$D prove when-it-cannot-read`. The log and the pictures are in `target/proof/when-it-cannot-read`.

## Gotchas

- A notice goes by itself after six seconds.
- A dead sound output needs a pretend one: `reading_is_never_claimed_without_sound` and `an_output_that_never_starts_is_reported_and_holds_nothing_up` in `src/reader/tests.rs`.
