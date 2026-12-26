# Read less or more

While something is read, the user makes it less or more: a word, a sentence, a paragraph, a section, the page. More goes on from the same word.

## Sub-features

- `less-more-keys` takes less and more with ← and → while the reading key is held.
- `more-goes-on` goes on from the word being heard, without a gap.
- `size-in-the-bar` takes a size from the bar.
- `read-again` reads the last piece again.

## How to get to it (user POV)

- Hold the reading key and press ← or →.
- Choose `Word`, `Sentence`, `Paragraph`, `Section` or `Page` in the bar.
- Run `it less`, `it more`, `it size <name>` or `it again`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.
- `$D page web select=1` has printed the process number of a made-up page, `$P` below.
- `$D it key tap pid=$P` has started a reading, and `sizes` in `state` has more than one entry.

- **More.** Run `$D it key down pid=$P`, then `$D it key more`. `text` gets longer, and `word` does not go back.
- **Less.** Run `$D it key less`, then `$D it key up`. `text` is the paragraph again.
- **From the bar.** Run `$D click Word`. `size` is `word`, and `text` is one word.
- **Again.** Run `$D it again`. The same word is read once more.
- **All of it.** Run `$D prove less-and-more`. The log and the pictures are in `target/proof/less-and-more`.

## Gotchas

- The page around a selection is found after the first sound. Until then `sizes` is empty and less and more answer that there is nothing else.
- In a text without headings a section and the page are the same, so only one of them is offered.
