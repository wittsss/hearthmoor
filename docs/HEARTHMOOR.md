# Hearthmoor

An offline, top-down RPG built on the benilla engine: click to move, tab-target fights, skills
that level 1–99 from use, RuneScape-style, and a quest chain per zone. There is no server. The hero,
the creatures and the people are local units the engine dresses with the player's own 1.12.1 client
data. The code lives in `crates/benilla-app/src/hearthmoor/`, and the launcher is
`crates/hearthmoor`.

## Running it

1. A 1.12.1 client at `WoW/` (gitignored), as benilla needs.
2. The zone file: a local VMaNGOS world database exported by
   `scripts/hearthmoor-export.ps1` into `hearthmoor-data/northshire.toml`. It is gitignored,
   because VMaNGOS data is GPL. It holds the creatures (stats, spawns) and the people (looks,
   titles, spots, held items).
3. `cargo run --profile play -p hearthmoor`

The save game is `benilla-config/hearthmoor/save.toml`: skill XP and quest progress.

## Playing

| Input | Does |
| --- | --- |
| Left click ground | Walk there |
| Left or right click a creature, or Tab | Fight it (auto-attack until it falls) |
| Left click a person or their name | Walk over and talk |
| 1, 2 | Heroic Strike, Thunder Clap (once a trainer teaches them) |
| Shift+1/2, or right-click a slot | Auto-cast on/off |
| Esc | Stand down / close the talk window |
| Wheel, Q/E, middle-drag | Zoom, turn the camera |

Skills: Melee (swings), Defence (blows taken), Heroic Strike and Thunder Clap (their uses). One XP
per point of damage, on the curve `40 · (level − 1)^2.2`. Combat level is
`0.4 · (Melee + Defence) + 0.1 · (both abilities)`.

## Northshire Valley: the tutorial (levels 1–6)

The quests are Hearthmoor's own writing, in `hearthmoor/content/northshire.toml`. Each one
teaches one thing:

| # | Quest | Giver | Teaches | Reward |
| --- | --- | --- | --- | --- |
| 1 | A Watchful Welcome | Deputy Willem | Talking, quest markers | Melee XP |
| 2 | Wolves at the Treeline | Marshal McBride | Fighting, Tab, health | Melee, Defence XP |
| 3 | Report to the Trainer | McBride → Llane Beshere | Abilities | Heroic Strike |
| 4 | Steel Discipline | Llane | Cooldowns, auto-cast | XP |
| 5 | Pelts for the Tanner | Eagan Peltskinner | Drops | Defence XP |
| 6 | Scrap for the Forge | Janos Hammerknuckle | Gear | Militia Shortsword & Worn Wooden Shield |
| 7 | The Ringing Blow | Llane | Skill levels (Melee 5) | Thunder Clap |
| 8 | Thunder in the Ranks | Llane | Fighting crowds | XP |
| 9 | The Echo Ridge Kobolds | McBride | — | XP |
| 10 | Brigands in the Vineyard | McBride | Tougher foes | XP |
| 11 | The Man Behind the Mask | McBride | A boss: Garrick Padfoot | Guardsman's Longsword & Lion-Crest Shield |

A gold label points the way to the nearest thing the quest log wants: a foe to fight, the person to
hand a finished quest to, or, with nothing taken, someone with a quest to give. It sits over the
goal when the goal is on screen, and on the screen's edge (« » ^ v) when it is not.
Quest, loot, level-up and talk sounds are the client's own interface sounds, by `SoundEntries`
name (`hearthmoor/sounds.rs`).

Gear tiers (`hearthmoor/gear.rs`) add swing damage and block, and change what the hero holds.
McBride and Llane stand indoors in the database. The content moves them outdoors
(`npc_place`), because the camera cannot see under the abbey roof.

## Test switches

`hearthmoor/devrun.rs` drives unattended runs:

- `HEARTHMOOR_AUTOQUEST=1` plays the whole chain: it talks, accepts, fights what each objective
  asks, rests when hurt and hands quests in.
- `HEARTHMOOR_EXIT_WHEN_DONE=1` quits when the chain is done.
- `HEARTHMOOR_TOUR=1` visits each quest giver, logs whether they stand indoors and takes a picture.
- `HEARTHMOOR_SPEED=3` runs game time at 3×.
- `HEARTHMOOR_SHOTS=<dir>` and `HEARTHMOOR_SHOT_EVERY=<s>` write pictures.
- `HEARTHMOOR_MAX_S=<s>` quits after that many seconds.
- `HEARTHMOOR_AUTOFIGHT=1` fights whatever is nearest.
- `BENILLA_HOME=<dir>` keeps a test run's save apart from yours.

Example:

```powershell
$env:HEARTHMOOR_AUTOQUEST="1"; $env:HEARTHMOOR_EXIT_WHEN_DONE="1"; $env:HEARTHMOOR_SPEED="3"; $env:WOW_NOSOUND="1"; .\target\play\hearthmoor.exe
```
