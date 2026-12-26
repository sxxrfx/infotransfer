# Try it

1. **Quit the old InfoTransfer first.** Both listen to the same key, so both would read.
2. Open the new one. It has its own name and settings; the old app and its settings stay as they are.

   ```sh
   open "target/InfoTransfer 2.app"
   ```

   If it isn't there, `sh app/build.sh` makes it in about a minute.
3. Its window takes you through three steps. macOS asks once whether InfoTransfer 2 may use
   Accessibility; that is how it sees the text you select.
4. The last step is a sentence to try it on. When it has been read, you see how long the first sound took.
5. Select text in any app, or just point at a paragraph, and **tap right Option**.

| While it reads | |
|---|---|
| Tap again | Pause, and go on |
| Hold right Option, then ← → | Less or more: word, sentence, paragraph, section, page |
| Hold right Option, then ↑ ↓ | Faster or slower |
| Hold right Option and drag | Read what is in the box, pictures too |
| Escape | Stop |

**Settings:** open InfoTransfer again while it runs. While something is read, five small bars in the menu
bar open them too. They can stay there for good; the settings say what that costs.

After every new build macOS sees a different app and asks for the permission again. If the switch
in System Settings is already on, turn it off and on.

## From the command line

```sh
it() { "target/InfoTransfer 2.app/Contents/MacOS/InfoTransfer" "$@"; }
it help
it read "Hello there."
it set speed=1.3 begin=page
it state
it show settings
it screenshot settings.png
it drive on        # lets cua-driver press the buttons, with InfoTransfer's permission
```

## Check it

```sh
cargo test --lib                    # text, pronunciation, voice, reading: seconds
cargo test --test app -- --ignored --test-threads 2  # the built app: both programs, the key, crashes, opening it twice
python3 .claude/skills/verify-infotransfer/drive.py prove       # every feature, with pictures in target/proof
sh .claude/skills/verify-order-of-events/check.sh               # Escape always silences it, in every order of events
```

All of them run hidden, open no sound output, use made-up pages, and leave the mouse and your own copy alone. For half
a second one step takes the real keys, to see that macOS gives them back.
[What was checked last](VERIFIED.md).
