# Try it

1. **Quit the old InfoTransfer first.** Both listen to the same key, so both would read.
2. Open the new one. It has its own name and settings; the old app and its settings stay as they are.

   ```sh
   open "target/InfoTransfer 2.app"
   ```

   If it isn't there, `sh app/build.sh` makes it in about a minute.
3. Its window takes you through three steps. macOS asks once whether InfoTransfer 2 may use
   Accessibility; that is how it sees the text you select.
4. Select text in any app, or just point at a paragraph, and **tap right Option**.

| While it reads | |
|---|---|
| Tap again | Pause, and go on |
| Hold right Option, then ← → | Less or more: word, sentence, paragraph, section, page |
| Hold right Option, then ↑ ↓ | Faster or slower |
| Hold right Option and drag | Read what is in the box, pictures too |
| Escape | Stop |

The five small bars in the menu bar open the settings.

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
```
