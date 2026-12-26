# The command line

Everything the app does can be done and asked from a terminal, with answers in JSON.

## Sub-features

- `cli-help` lists every command, also while the app is closed, and for `--help` too.
- `cli-closed` says when the app is not open.
- `cli-wrong` names a wrong command.
- `cli-stdin` takes a text from standard input.
- `cli-exit` ends with 0, or with 1 after a problem.
- `cli-private` lets no other user in.

## How to get to it (user POV)

- Run the program inside the app: `"InfoTransfer 2.app/Contents/MacOS/InfoTransfer" help`.

## Driving it with drive.py

Preconditions:

- `$D start` has printed the state of a copy that waits.

- **Ask.** Run `$D it help`. `commands` has more than 25 entries.
- **Make a mistake.** Run `$D it raed Hello`. `error` names `raed`, and the exit code is 1.
- **All of it.** Run `$D prove command-line`. The log and the pictures are in `target/proof/command-line`.

## Gotchas

- Without a word the program is the app itself, and opens. Any word, also one with a dash, is a command.
- `read -` waits for the end of standard input.
