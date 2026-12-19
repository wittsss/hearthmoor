# Hearthmoor

An offline, top-down RPG built on the benilla engine: click to move, tab-target fights, skills
that level 1–99 from use, RuneScape-style, abilities you press, and a quest chain per zone. There is no server. The hero,
the creatures and the people are local units the engine dresses with the player's own 1.12.1 client
data. The game is its own crate, `crates/hearthmoor-game`, and the launcher is `crates/hearthmoor`.
The game reaches the client only through `benilla_app::host` and starts it with
`benilla_app::run_offline`, so a change to the game rebuilds that crate alone: test it with
`cargo test -p hearthmoor-game`.

## Running it

1. A 1.12.1 client at `WoW/` (gitignored), as benilla needs.
2. The zone file: a local VMaNGOS world database exported by
   `scripts/hearthmoor-export.ps1` into `hearthmoor-data/northshire.toml`. It is gitignored,
   because VMaNGOS data is GPL. It holds the creatures (stats, spawns) and the people (looks,
   titles, spots, held items), the vendors' stock, and, for Mining and Blacksmithing, the zone's
   game objects: `[[gameobject]]` templates (Copper Vein, and every forge and anvil, found as
   spell-focus objects by name) with their `[[go_spawn]]` placements, plus the trade items (Mining
   Pick, Copper Ore, Copper Bar and the Copper Bar recipes' products). Brother Danil's stock gains
   the Mining Pick, a `vendor_extra` row in the script's zone config. A zone file exported before
   this still loads, without them: **re-run the export** (the owner does, never an agent) to get them.
3. `cargo run --profile play -p hearthmoor`

The save game is `benilla-config/hearthmoor/save.toml`: skill XP (Attack, Strength, Defence), quest progress, the purse, the
items the hero carries and wears, and the durability each has lost (save version 3).

Player settings live in `benilla-config/hearthmoor/settings.toml` (`settings.rs`): video resolution
and windowed/fullscreen mode, Master / Music / Effects volumes, and the four ability slot keybinds
(all applied live without restart, with atomic saves and safe fallback to defaults if missing or
corrupt).

## Playing

| Input | Does |
| --- | --- |
| Left click ground | Walk there |
| Left or right click a creature, or Tab | Fight it (white swings are automatic until it falls) |
| Left click a person or their name | Walk over and talk |
| Left click a sparkling corpse | Walk over and loot it (the stock loot window); Shift-click takes it all |
| "Let me browse your goods", or talk to a vendor | The stock merchant window: click to buy, right-click a bag item to sell |
| The merchant window's repair button (an armorer) | Mends the gear that has lost durability, at the price the window shows |
| 1, 2, 3, 4 (rebindable) | Heroic Strike, Thunder Clap, Rend, Revenge (when unlocked; abilities fire only when pressed) |
| Accurate, Aggressive, Defensive buttons | The combat style: which skill the damage you deal trains |
| Settings button (bottom-left) | Open/close the Settings menu (video, audio, ability keybinds, Apply & Save, Reset Defaults) |
| Esc | Cancel keybind capture / close Settings / stand down or close the talk window |
| Wheel, Q/E, middle-drag | Zoom, turn the camera |
| B | The bags (the stock WoW backpack) |
| C | The character window (the stock paper doll) |
| Right-click an item in the bags | Wear it (or take it off, from the character window) |
| Drag an item out of the bags | Destroy it |
| F12 | Save a bug report (`benilla-config/hearthmoor/bug-reports/`) |
| F1 *(dev builds only)* | Open the developer note chat: captures the frame first, then saves a `.png` + `.json` pair under `.devnotes/` (`devchat.rs`) |

### Skills, styles and abilities

Skills are Attack, Strength and Defence, 1–99, on RuneScape's XP curve (83 XP for level 2, 1,154
for 10, 13,034,431 for 99; `skills.rs`). Damage dealt trains the style's skill and damage taken
trains Defence, both at 4 XP per point. Combat level is the mean of the three skills.

| Skill | Trained by | Does |
| --- | --- | --- |
| Attack | Accurate style (the default) | Unlocks and scales Heroic Strike and Rend |
| Strength | Aggressive style | Raises the swing's damage (max hit); unlocks and scales Thunder Clap |
| Defence | Defensive style, and every blow taken | Raises max health; softens blows 1% per level (capped at 60%, with armor); unlocks and scales Revenge |

Abilities do not level; they unlock at a skill level, and some also need a trainer quest. They are
data in `content/abilities.toml` (cooldown, rage cost, hit, effects), and each builds on an
earlier one's effect:

| Key | Ability | Unlock | Does |
| --- | --- | --- | --- |
| 1 | Heroic Strike | Attack 1, Llane's quest | A heavy hit; 1.5× on a Dazed foe; adds 3 s to a Bleed |
| 2 | Thunder Clap | Strength 5, Llane's quest | Hits and Dazes everything within 8 yards |
| 3 | Rend | Attack 10 | 12 s of Bleeding |
| 4 | Revenge | Defence 10 | Hits harder than Heroic Strike and Dazes, but only in an Opening |

Effects (`effects.rs`): Dazed (6 s, creatures move at half speed), Bleeding (12 s, a tick every
2 s), Opening (4 s after a creature dodges the hero or the hero blocks); Sundered is defined for a
later ability. Creatures dodge 5% of the hero's swings and abilities; the hero blocks 5% of hits
with a shield worn. A button glows while its payoff is ready.

## Northshire Valley: the tutorial (levels 1–6)

The quests are Hearthmoor's own writing, in `hearthmoor-game/src/content/northshire.toml`. Each one
teaches one thing:

| # | Quest | Giver | Teaches | Reward |
| --- | --- | --- | --- | --- |
| 1 | A Watchful Welcome | Deputy Willem | Talking, quest markers | Attack XP |
| 2 | Wolves at the Treeline | Marshal McBride | Fighting, Tab, health; the bags and wearing gear | Wolfskin Bracers |
| 3 | Report to the Trainer | McBride → Llane Beshere | Abilities | Heroic Strike |
| 4 | Steel Discipline | Llane | Cooldowns | Outfitter Gloves |
| 5 | Pelts for the Tanner | Eagan Peltskinner | Drops | Soft Fur-lined Shoes |
| 6 | Scrap for the Forge | Janos Hammerknuckle | Weapons and armor | Militia Shortsword |
| 7 | The Ringing Blow | Llane | Skill levels (Strength 5) | Thunder Clap, Tapered Pants |
| 8 | Thunder in the Ranks | Llane | Fighting crowds | Ensign Cloak |
| 9 | The Echo Ridge Kobolds | McBride | — | Outfitter Belt |
| 10 | Brigands in the Vineyard | McBride | Tougher foes | Layered Tunic |
| 11 | The Man Behind the Mask | McBride | A boss: Garrick Padfoot | Pikeman Shield |

A gold label points the way to the nearest thing the quest log wants: a foe to fight, the person to
hand a finished quest to, or, with nothing taken, someone with a quest to give. It sits over the
goal when the goal is on screen, and on the screen's edge (« » ^ v) when it is not.
Quest, loot, level-up and talk sounds are the client's own interface sounds, by `SoundEntries`
name (`hearthmoor-game/src/sounds.rs`).

### Items, the bags and the character window

The hero is a real player to the client. `hearthmoor-game/src/realm.rs` stands in for a server for the hero
and its items only: it creates the hero (a human warrior) and every item it carries, answers the
client's item and name queries from the zone file's `[[item]]` rows (exported from VMaNGOS'
`item_template`), and applies what the stock bags and character window ask (wear, take off,
swap, split, destroy) by the rules in `hearthmoor-game/src/inventory.rs`. So the bags, the paper doll and
the item tooltips are the stock WoW interface, and the body in the world and on the paper doll is
dressed from what is worn, as the client dresses any player.

The hero starts in a human warrior's kit (Recruit's Shirt, Pants and Boots, Worn Shortsword, Worn
Wooden Shield). Each quest after the first gives one piece into the backpack; a quest whose items
will not fit waits until there is room. Equipment requirements follow the item's `required_level`
above 1: weapons (excluding miscellaneous tools like the Mining Pick) require that level of Attack,
and armor and shields (excluding cosmetic shirts and tabards) require that level of Defence. What is
worn counts in the fight: the main-hand weapon's average damage adds to each swing, and armor
softens blows as 1.12 does, `armor / (armor + 400 + 85 x attacker level)`, on top of Defence's 1%
per level (capped at 60%).

`hearthmoor-game/src/stockui.rs` hides the parts of the stock interface that Hearthmoor's own panels replace
(action bars, unit frames, minimap, chat) and clears the stock bindings on Tab and 1 to 4 for the
session. A save from before items gets the starting kit and the items of the quests it had done.
McBride and Llane stand indoors in the database. The content moves them outdoors
(`npc_place`), because the camera cannot see under the abbey roof.

### Death and repairs

Death costs durability, not money. Each death takes 10% of maximum durability from every worn item
that has durability, at least one point each. The chat says "Your equipment has been damaged (10%
durability)." and names any item that broke.

An item at 0 durability is broken. It adds no armor or weapon damage, but it stays worn, until an
armorer repairs it.

The armorers are Janos Hammerknuckle, Dermot Johns and Godric Rothgar. Their repair is the merchant
window's repair button. It mends everything that has lost durability, worn or carried, at vanilla's
price: points lost × the item level's cost for its weapon or armor type (`DurabilityCosts.dbc`) × its
quality's multiplier (`DurabilityQuality.dbc`). If the purse cannot pay the whole bill, nothing is
mended.

## Test switches

`hearthmoor-game/src/devrun.rs` drives unattended runs:

- `HEARTHMOOR_AUTOQUEST=1` plays the whole chain: it talks, accepts, fights what each objective
  asks, rests when hurt and hands quests in. It wears each reward, and pictures the bags and the
  character window before and after.
- `HEARTHMOOR_EXIT_WHEN_DONE=1` quits when the chain is done.
- `HEARTHMOOR_TOUR=1` visits each quest giver, logs whether they stand indoors and takes a picture.
- `HEARTHMOOR_SPEED=3` runs game time at 3× (clamped to `0.1`–`16`). Above 4×, `Time<Virtual>`'s
  `max_delta` shrinks (`(1.0 / speed).min(0.25)`) because Bevy clamps raw frame time before scaling,
  keeping each hitch frame bounded to one game second, and the bot's dialog and loot pauses run on
  game time rather than real time.
- `HEARTHMOOR_SEED=<n>` seeds the game's random rolls (wander points, damage). Frame timing is still
  real, so runs with the same seed are similar rather than identical.
- `HEARTHMOOR_SHOTS=<dir>` and `HEARTHMOOR_SHOT_EVERY=<s>` write pictures.
- `HEARTHMOOR_MAX_S=<s>` quits after that many seconds.
- `HEARTHMOOR_DIE_AT=40,70,100` drops the hero dead at each of those real seconds in; with
  `HEARTHMOOR_AUTOQUEST` the log shows `bot: gear [...] purse ...` after each death and repair.
- `HEARTHMOOR_AUTOFIGHT=1` fights whatever is nearest.
- `HEARTHMOOR_OPEN=1` opens the bags and the character window ten seconds in.
- With `HEARTHMOOR_AUTOQUEST`, the bot also wears each reward through the stock bag's right-click.
- `HEARTHMOOR_BUGREPORT_AT=<s>` makes one bug report that many real seconds in, as if F12 were
  pressed: the folder `benilla-config/hearthmoor/bug-reports/<UTC yyyymmdd-hhmmss>/` with
  `screenshot.png`, `save.toml`, `log.txt` and `info.txt` (`bugreport.rs`).
- `HEARTHMOOR_PANIC_AT=<s>` panics on purpose at that many real seconds, to prove the crash
  report: `benilla-config/Diagnostics/crash-<unix>.txt` holds the message, a backtrace and the
  last 200 log lines.
- `HEARTHMOOR_DEVNOTES_DIR=<dir>` *(dev builds only)* overrides where F1 developer notes save
  (default: `<repo root>/.devnotes/`).
- `HEARTHMOOR_DEVNOTE_AT=<s>` and `HEARTHMOOR_DEVNOTE_TEXT=<text>` *(dev builds only)* inject F1,
  type `<text>` (default `"devchat test wwww"`), and press Enter at that many real seconds in-world.
- `HEARTHMOOR_DEVNOTE_ESC_AT=<s>` *(dev builds only)* injects F1 and then Esc, and logs whether the
  stock `GameMenuFrame` is shown afterward.
- `BENILLA_HOME=<dir>` keeps a test run's save apart from yours.
- `HEARTHMOOR_BALANCE=<dir>` (with `HEARTHMOOR_AUTOQUEST`) makes the run a balance probe; see
  below. `1` means `target/balance/`.

Example:

```powershell
$env:HEARTHMOOR_AUTOQUEST="1"; $env:HEARTHMOOR_EXIT_WHEN_DONE="1"; $env:HEARTHMOOR_SPEED="3"; $env:WOW_NOSOUND="1"; .\target\play\hearthmoor.exe
```

### The balance probe

With `HEARTHMOOR_BALANCE=<dir>` the bot's run is measured and written as two CSVs, named by the
UTC time the run clock started (`YYYYMMDD-HHMMSS`). A relative `<dir>` is relative to the working
directory; `1` means `target/balance/`. The run clock starts once the loading screen is down and
the hero stands in the world, and stops when every quest is done (`completed` 1) or the run is cut
off, by `HEARTHMOOR_MAX_S` or a closed window (`completed` 0, whatever was reached is written).

- `<stamp>-quests.csv`: one row per quest handed in. `game_s` and `real_s` run from accept to
  hand-in (`accepted_s` is when it was taken, in game seconds into the run); `deaths`, `kills`,
  `xp_<skill>`, `xp_total` (the reward included), `copper_gained` and `copper_spent` count what
  happened inside that span. Quests taken while another is open overlap, and each counts
  everything in its own span; `overlaps` lists the other quests' numbers.
- `<stamp>-run.csv`: one row. Game and real time, deaths, kills, `xp_per_game_hour`,
  `deaths_per_game_hour`, the final skill levels, `copper_end`, `copper_gained` and
  `repair_copper` (all copper spent: the bot buys nothing, so the repair bills).

The log says `balance: run <stamp> clock started`, a `balance: quest ...` line per hand-in and
`balance: wrote ...` at the end; a run is valid when it has all of them and `bot: every quest is
done`.

`scripts/balance-run.ps1 -Runs N [-Speed X] [-Parallel P] [-Seed S] [-Profile dev|play] [-NoBuild]`
builds once and plays N runs, up to `-Parallel` at a time (default 3), each with its own scratch
`BENILLA_HOME`, seed (`-Seed` + run index) and log into `target/balance/<stamp>/`. It records each
run's real start, end and worst frame hitch in `schedule.csv`, checks each run from its log, and
prints the report. Its default speed is 4×; up to 16× stays within ~10% of 4× on quest times and
deaths while finishing a 5-run `-Parallel 3` batch in about 2 minutes of wall time. Because frame
timing is real, `HEARTHMOOR_SEED` makes runs comparable rather than bit-identical.
`scripts/balance-report.py <folder>` (standard library only) reads the CSVs and `schedule.csv` again
at any time: a table per quest (median and worst game time, deaths, XP), a summary per run, a
wall-clock / concurrency table (`real/game x speed` flags when parallel runs slow each other), and
flags for any quest whose median game time is over five minutes or that killed the hero more than
once in a run.

```powershell
.\scripts\balance-run.ps1 -Runs 5 -Speed 16 -Parallel 3
python scripts\balance-report.py target\balance\<stamp>
```
