# Testing with the real game

For Windows, in PowerShell, in the folder of the repository. Play **against bots**. Do not test live tips in a match with people.

## 1. Build and check without the game

```powershell
cargo build --release --locked -p gloam-cli
.\target\release\gloam.exe gpu
.\target\release\gloam.exe demo
.\target\release\gloam.exe review
```

Expected: `gpu` marks one card with `*`, `demo` opens the window with a made-up match, `review` lists finished matches or says
that there are none.

## 2. Connect the game

Close Underlords first.

```powershell
.\target\release\gloam.exe setup
```

This adds `game\dac\cfg\gamestate_integration\gamestate_integration_gloam.cfg`. Set the game to borderless or windowed.

## 3. Play one match against bots

Start `gloam.exe`, then Underlords, then a match against bots. Check:

| When | Expected | If not |
| --- | --- | --- |
| Match starts | The window stops waiting | Add the Steam launch option `-gamestateintegration`, restart the game |
| First shop | HP, gold, level and shop are the same as in the game | Note the round and what differs |
| Board | Every hero is on the same cell as in the game | Note hero, cell in the game, cell in gloam |
| Stars | A 2-star hero shows as 2-star | Note it: the feed may count from 0 |
| Shop and tips | They change within about a second | Note the delay |
| Underlord | The four choices are the same as in the game | Note the round |
| Match ends | The footer counts one more match | Run `gloam train` and note the text |

## 4. After the match

```powershell
.\target\release\gloam.exe review
```

Place and gold must match what you saw. Note the kind and mode it prints for a match against bots: that is not known yet.

## 5. Undo

```powershell
.\target\release\gloam.exe setup --remove
```

Do not put `console.log` or screenshots with names into an issue: this repository is public, and the log holds account numbers.
