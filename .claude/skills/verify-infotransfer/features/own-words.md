# Words said your way

The user teaches Heart how to say a word, and can take that back.

## Sub-features

- `words-add` takes a word and how to say it.
- `words-said` says it that way.
- `words-back` forgets it, and puts it back.

## How to get to it (user POV)

- Open the settings, choose the number of words in the sentence, then `Add a word`.
- Read one word and choose `Say it differently` in the bar.
- Run `it say-as <word> <say>` and `it forget <word>`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D it show settings` and `$D click "My words"` have opened the list.

- **Add.** Run `$D click "Add a word"`. `$D controls` lists `Written` and `Said as`. Fill both, or run `$D it say-as Nguyen win`.
- **Hear it.** Run `$D it read Nguyen.` and `$D it wait for=idle`.
- **Take it back.** Run `$D click Remove`, then `$D click "Put Nguyen back"`. `settings.own_words` is empty, then has the word again.
- **All of it.** Run `$D prove own-words`. The log and the pictures are in `target/proof/own-words`.

## Gotchas

- Return in a field saves it, or goes to the other field when that one is empty. Leaving the field saves too.
- `cua-driver set_value` counts as typing and leaving, so both fields set from outside add the word.
- `it say-as <word> <say> instead=<other>` corrects how a word is written and keeps its place in the list.
