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
| K | Open/close the crafting panel (lists only recipes usable where you stand: Alchemy anywhere, plus Forge/Anvil when beside them; the Anvil also has a Repair tab that mends worn gear with bars) |
| Right-click an item in the bags | Wear it (or take it off, from the character window), or use a potion or elixir (with no vendor window open) |
| Drag an item out of the bags | Destroy it |
| F12 | Save a bug report (`benilla-config/hearthmoor/bug-reports/`) |
| F1 *(dev builds only)* | Open the developer note chat: captures the frame first, then saves a `.png` + `.json` pair under `.devnotes/` (`devchat.rs`) |

### Skills, styles and abilities

Skills are Attack, Strength and Defence, 1–99, on RuneScape's XP curve (83 XP for level 2, 1,154
for 10, 13,034,431 for 99; `skills.rs`). Damage dealt trains the style's skill and damage taken
trains Defence, both at 0.22 XP per point (`XP_PER_DAMAGE`). Combat level is the mean of the three
skills. Creature toughness sits in `content/creatures.toml` as data-driven HP and damage multipliers
by level and tier (`normal` and `boss`, where `boss` covers VMaNGOS `rank > 0` or unique
single-spawn creatures, with optional `[[tier_override]]` by name), applied over the exported
VMaNGOS baseline when each creature spawns.

On top of the tiers, `[[creature_override]]` rows tune one creature entry as an **elite**: `tier`,
`hp_mult`, `damage_mult` and `attack_speed_mult` (over the tier and level rows), `drops` (items it
drops on top of its loot table, each rolled on its own at its `chance`: `{ item, chance }`, the chance
in (0, 1] and 1 when left out), `when_quest` (the override applies once that
quest is taken, in the log or handed in; a creature already standing whole picks it up at once and
again after every respawn; an entry may have one row per quest, and the first listed whose quest is
taken wins, so the later quest's row comes first) and `[[creature_override.phase]]` rows. A phase fires once a fight when
its `below_hp` share of maximum health is passed: it can `say` a line in the chronicle, `call`
`{ entry, count }` fighters from beside it (ordinary spawns of that creature, already on the hero,
with no respawn row, sent away if the chase ends) and speed its swings with `attack_speed_mult`
(an enrage). Phases and the swing rate reset when it is whole again at home. Two more optional
parts make an elite a fight that takes thought, built only on effects both kits already have:
`[creature_override.strike]` is a **telegraphed heavy blow** (`every_s` between one landing and the
next wind-up, `first_s` before the first, `windup_s` of wind-up, `damage_mult` times a swing,
`stumble_mult`, `say`, `stumble_say`) and `[[creature_override.bandage]]` rows are **bandages**
(`below_hp`, `heal` as a share of maximum health, `over_s`, `say`, `fail_say`). The rows are checked
against the zone file and the quests at start-up (`creature tuning:` warnings) and by the tests.
Creatures have no armor in the fight, so there is no `armor_mult`.

The heavy blow is in plain sight. When the wind-up begins the foe says so in the chronicle (a red
line) and the host has no way to show a creature casting, so Hearthmoor draws its own **bar under the
target frame** (`ui::refresh_cast`, for whichever foe is winding up, whoever the hero has targeted):
its name and a bar that fills over `windup_s`. No swings land while it fills. When it is full the
blow lands: **if the foe is Dazed at that moment it stumbles**, the blow does `stumble_mult` of its
damage and the hero gets an Opening (so a Warrior can answer with Revenge, which Dazes again);
otherwise it lands whole. A bandage is the same bar in green: the foe stops swinging, heals `heal`
evenly over `over_s`, and damage does not stop it. It begins by tearing off the old wrapping,
which **clears any Bleeding on the foe**, and **a bleed laid on it while it binds** soaks the
bandage through (`fail_say`); the row is spent either way, so a bleed pressed ahead of time is
wasted and the bleed that counts is the one pressed during the bar. Both are once per row per fight; they wait on each other (a bandage
begins when no blow is winding, and no wind-up begins while a bandage binds), and all of it resets
when the foe is whole again at home.

The one elite is **Garrick Padfoot at the capstone** (quest 28): `bounty_padfoot` turns on a Garrick
with 10x the Boss tier's HP (about 13,950) and 0.8x its damage, and a fight that takes thought
(the numbers are `content/creatures.toml`'s; the fight lasts about 65 to 80 game seconds for a
Warrior that answers it, 80 to 115 for a Rogue, and 25 to 40 more for a hero that mashes):

- **A heavy strike about every 15 s** (the first 10 s in). Garrick says "draws back his blade!", the
  bar under the target frame fills for 2 s, and the blow lands at 8x a swing (about 32 to 40 HP,
  a tenth of a capstone hero's health). If he is **Dazed** as it lands he stumbles, "his blow gone
  wide": half of that, and the hero gets an Opening. Thunder Clap, Gouge or Revenge answers it,
  and Revenge answers the stumble.
- **A bandage at 50% and at 25% health.** He stops swinging and heals 25% of his maximum (about
  3,500 HP) over 3 s. Damage does not stop him; **a fresh bleed does** (Rend, Rupture). He tears
  off the old wrapping as he starts, so a bleed already on him is cleared and does not count: the
  Rend or Rupture has to be pressed *while he binds* (the green bar is the cue, three seconds), and
  one that is on cooldown or unaffordable at that moment lets him heal. So the bleed is held back
  (off cooldown, its Rage or Energy kept) as the mark nears, and that costs the damage it would
  have done. A hero that does so is rewarded; one that presses Rend on cooldown finds it
  just used.
- **The adds and the enrage stay.** Below 50% he calls two Defias Thugs, below 25% he swings 1.3x as
  fast, and the fighters he calls come first.

He drops three vanilla uncommons on top of his loot table, each rolled on its own: a Jeweled Dagger
(80%, required level 5), and a Burnt Leather Vest and Burnt Leather Breeches (30% each), the two
pieces of [Padfoot's Burnt Leathers](#item-sets).
`scripts/zones.psd1`'s `items` exports them for him (another drop is an item named there, a
re-export, then a row in `drops`). The rolls use the game's seeded `Rng`, so `HEARTHMOOR_SEED` runs
are alike; each kill logs `hearthmoor: elite drop: <item> fell from Garrick Padfoot`. In quest 11
(`padfoot`) he is still the plain Boss, stats and swing exactly the tier's, with a second, drops-only
row (`when_quest = "padfoot"`): a 15% Jeweled Dagger. It is no elite (no phases, no heavy strike or
bandage, no `elite fight` in the log; `hearthmoor: Garrick Padfoot carries drops: ...` says it is
on), and listed after the elite's row, so a Garrick standing whole when `bounty_padfoot` is taken
becomes the elite at once, with the elite's own 80% dagger and set pieces instead. The bot answers
his mechanics (see `HEARTHMOOR_AUTOQUEST` below), then cuts the called thugs down first and goes
back to him. In `HEARTHMOOR_AUTOQUEST` + `HEARTHMOOR_AUTOCRAFT` runs the fight is logged as
`hearthmoor: elite fight: ... after <s>s; hero low <pct>%; called <n>; enraged <bool>; wind-ups
dazed <n> undazed <n>; bandages healed <n> failed <n>`, with a line each time a wind-up begins and
lands and a bandage starts, heals or fails.

| Skill | Trained by | Does |
| --- | --- | --- |
| Attack | Accurate style (the default) | Unlocks and scales Heroic Strike and Rend |
| Strength | Aggressive style | Raises the swing's damage (max hit); unlocks and scales Thunder Clap |
| Defence | Defensive style, and every blow taken | Raises max health; softens blows 1% per level (capped at 60%, with armor); unlocks and scales Revenge |

Abilities do not level; they unlock at a skill level, and some also need a trainer quest. They are
data in `content/abilities.toml` (cooldown, resource cost, hit, effects), and each builds on an
earlier one's effect. Warrior abilities spend Rage (built from white swings, bleeds and damage
taken; spenders do not refund Rage); Rogue abilities spend regenerating Energy (16.5/s). Both
Heroic Strike and Sinister Strike are gated behind Llane's trainer quest so both kits start equal:

| Key | Warrior / Rogue | Unlock | Does |
| --- | --- | --- | --- |
| 1 | Heroic Strike / Sinister Strike | Attack 1, Llane's quest | Warrior: heavy hit, 1.5× on Dazed, +3 s to Bleed (28 Rage, 1.5 s CD). Rogue: quick strike that stacks Sundered, 1.25× on Dazed, 1.15× on Bleeding (40 Energy, 0.5 s CD) |
| 2 | Thunder Clap / Gouge | Strength 5 (Thunder Clap: Llane's quest) | Warrior: hits and Dazes within 8 yd (15 Rage, 8 s CD). Rogue: single-target hit and Daze (20 Energy, 10 s CD) |
| 3 | Rend / Rupture | Attack 10 | 12 s of Bleeding (10 Rage / 22 Energy) |
| 4 | Revenge / Eviscerate | Defence 10 | Warrior: heavy hit + Daze during an Opening (5 Rage). Rogue: finisher consuming Sundered stacks, bonus vs Bleeding and Dazed (30 Energy) |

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
| 3 | Report to the Trainer | McBride → Llane Beshere | Abilities | Heroic Strike / Sinister Strike |
| 4 | Steel Discipline | Llane | Cooldowns | Outfitter Gloves |
| 5 | Pelts for the Tanner | Eagan Peltskinner | Drops | Soft Fur-lined Shoes |
| 6 | Scrap for the Forge | Janos Hammerknuckle | Weapons and armor | Militia Shortsword |
| 7 | The Ringing Blow | Llane | Skill levels (Strength 5) | Thunder Clap, Tapered Pants |
| 8 | Thunder in the Ranks | Llane | Fighting crowds | Ensign Cloak |
| 9 | The Echo Ridge Kobolds | McBride | — | Outfitter Belt |
| 10 | Brigands in the Vineyard | McBride | Tougher foes | Layered Tunic |
| 11 | The Man Behind the Mask | McBride | A boss: Garrick Padfoot (plain Boss stats; 15% chance of a Jeweled Dagger) | Pikeman Shield |
| 12 | Bars for the Armorer | Godric Rothgar | Smelting: hand in 4 Copper Bars (needs `scrap`) | Blacksmithing XP, Elixir of Minor Defense |
| 13 | A Blade for the Watch | Godric → Deputy Willem | Smithing: craft a Copper Dagger | Blacksmithing XP, Elixir of Lion's Strength |
| 14 | Herbs for Merissa | Merissa Stilwell | Herbalism: hand in 3 Peacebloom and 2 Silverleaf (needs `pelts`) | Herbalism XP |
| 15 | The Healer's Draught | Merissa | Alchemy: brew 2 Minor Healing Potions | Alchemy XP, Minor Healing Potion |
| 16 | A Craftsman's Standing | Janos Hammerknuckle | Reach Blacksmithing 5 and Alchemy 5 | Mining and Herbalism XP |
| 17 | Wolves Across the Border | Eagan Peltskinner | Collect Tough Wolf Meat (8) | Attack & Strength XP |
| 18 | Kobold Camp Cleanup | McBride | Slay Kobold Vermin (12) | Tarnished Chain Bracers |
| 19 | Investigate Echo Ridge | McBride | Collect Kobold Mining Candles (10) | Tarnished Chain Gloves |
| 20 | Skirmish at Echo Ridge | McBride | Slay Kobold Workers (12) & Kobold Laborers (4) | Tarnished Chain Leggings |
| 21 | Brotherhood of Thieves | Deputy Willem | Collect Red Burlap Bandanas (12) | Tarnished Chain Boots |
| 22 | Milly Osworth | Willem → Milly Osworth | Speak with Milly | Defence XP |
| 23 | Milly's Harvest | Milly Osworth | Recover Milly's Harvest crates (10) | Attack & Defence XP |
| 24 | Grape Manifest | Milly → Brother Danil | Deliver manifest | Tarnished Chain Belt |
| 25 | Stolen Abbey Supplies | Brother Danil | Recover Abbey Supply Crates (10) | Attack, Strength & Defence XP |
| 26 | Iron Defence | Llane Beshere | Reach Defence 18 | Tarnished Chain Vest |
| 27 | Shadows at the Shack | Deputy Willem | Slay Defias Thugs (16) | Attack, Strength & Defence XP |
| 28 | Bounty on Garrick Padfoot | Deputy Willem | Capstone: Garrick's Head, from an elite Garrick Padfoot (about 13,950 HP; a telegraphed heavy strike every 15 s that a Dazed Garrick stumbles through; a bandage at 50% and 25% that a bleed laid on while he binds spoils; calls two Defias Thugs below 50% HP and enrages below 25%; drops a Jeweled Dagger at 80%, and the Burnt Leather Vest and Breeches at 30% each) | Small Lustrous Pearl |

Quests 17-28 are the rest of vanilla Northshire, ending on the bounty on Garrick Padfoot.

Quests 12-16 are the trades line. They ask for no fight, so a hero can take them as soon as the
quest they need is done and finish them beside its other work. Rewards are small beside the skill
curve (30-50 XP; level 2 is 83, level 5 is 388), and there is no recipe reward: the Copper Dagger
pattern is already `scrap`'s, and every other recipe is known from the start.

Besides `kill`, `collect`, `use` and `level` (which takes any of the seven skills), an objective can be:

- `deliver` (`item`, `count`, `label`): hand over items already in the pack. The count is read
  live from the pack, so it fills as items arrive and unfills if they go; the turn-in takes them
  (`quests::take_deliveries`, applied by `realm::serve`). `item` is an `[item_map]` key of
  `content/recipes.toml`.
- `craft` (`recipe`, `count`, `label`): craft a recipe key of `recipes.toml` after taking the quest,
  counted from each `CraftEvent`, so progress is saved and a craft made earlier does not count.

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

### Item sets

A set is gear worth more worn together, and it is Hearthmoor's own: data in `content/sets.toml`,
not a row of the client's `ItemSet.dbc`. A `[[set]]` names its pieces (`item_template` entries) and
its `[[set.bonus]]` rows say what `pieces` worn do for a **kit**, so the same pieces help a Warrior
and a Rogue in their own way. A bonus is on while that many pieces are worn *and whole*: a piece at
0 durability gives nothing, as broken armor never does, and it is on again once the piece is
repaired. It follows the kit when the hero swaps (the other kit's row takes over). The effects are
two kinds, and neither can fire anything by itself: `cost_cut` (a pressed ability costs less of its
kit's resource) and `damage_vs` (a pressed ability hits a target with an effect harder). Abilities
still fire only when pressed. The bonus text is made from the effects.

| Set | Pieces | Warrior (2 pieces) | Rogue (2 pieces) |
| --- | --- | --- | --- |
| Padfoot's Burnt Leathers | Burnt Leather Vest, Burnt Leather Breeches (Garrick's drops) | Heroic Strike costs 3 less rage and deals 10% more damage to a Dazed target | Sinister Strike costs 5 less energy |

Where it shows. The stock item tooltip's set block needs an `ItemSet.dbc` row and a spell per bonus,
which a Hearthmoor-only set has not, so the set is text at the foot of each piece's tooltip
(`sets::describe`, in the item's description): the set's name and how many pieces are worn, each
piece (`(worn)`, `(broken)`), and the bonus of the kit that is active, green when on and grey when
not. The hero's item query answer is rebuilt from what is worn and the kit, and answered again to
the client whenever either changes, so a tooltip is never stale. Equipping the second piece writes
`Set bonus active: <set> (2 pieces): <bonus>.` in the chronicle (and `Set bonus lost: ...` when a
piece comes off or breaks; a kit swap alone is silent about the old kit). Each cast the bonus
touches logs `hearthmoor: set bonus: Heroic Strike costs 25 rage (base 28)` and
`... hit x1.10 harder, <damage> damage (x1.65 in all)`.

The quest bot wears a set piece from its pack when it beats what is worn in the slot or completes
the set (the other pieces are worn or carried), rechecked whenever the pack changes (one click at a
time, five tries at most); any other new piece it wears once, as before. Burnt Leather pieces bind
when equipped, so the stock bag asks first, and the bot clicks Okay on that question as a player
would. A reward worn over a set piece takes the set off for a moment: the bot puts the piece back. The rules are checked by the tests (`sets.rs`) and, against the
zone file, at start-up (`item sets:` warnings).

### Using items

Right-clicking a consumable in the stock backpack (when no vendor window is open) uses one from
the stack (`consume.rs`, answering `ClientCommand::UseItem`). As with abilities, nothing drinks on
its own; every use is triggered by the player. Consumables are data-driven in
`content/consumables.toml`, with 1.12.1 item and spell ids kept in its `[client]` adapter tables:

| Item | Group | Effect | Cooldown |
| --- | --- | --- | --- |
| Minor Healing Potion (`minor_healing_potion`) | `potion` | Restores 70–90 health instantly (clamped at max health) | 60 s |
| Elixir of Lion's Strength (`elixir_of_lions_strength`) | `battle_elixir` | **Might**: +10% melee and ability damage for 300 s | — |
| Elixir of Minor Defense (`elixir_of_minor_defense`) | `guardian_elixir` | **Fortified**: -10% damage taken for 300 s | — |

Using a potion while its group is on cooldown refuses the use with a chronicle line without
consuming the stack. Buffs live on the hero in `effects.rs`; drinking a new elixir replaces any
earlier buff in the same group while leaving other groups intact. Using an item shows floating text
over the hero, adds a chronicle line, and lists active buffs with their remaining time under the
health bar.

### Mining and Blacksmithing

Copper Veins (`content/nodes.toml`) are mined with a Mining Pick (Brother Danil sells it for 81
copper): a 3-second swing, 1-2 Copper Ore, 17.5 Mining XP per ore, the vein back after 60 seconds.
The zone file carries two veins, far to the north-west; `[[node_spawn]]` rows in `nodes.toml` add a
dozen on open ground along the quest path (the wolf treeline, the road east, the Echo Ridge camps,
the vineyard), so a hero who mines what it passes needs no camping. The Forge and Anvil stand beside
Janos Hammerknuckle. Smelting trains Mining (12.5 XP a bar); smithing trains Blacksmithing at the
Anvil. The recipes are `content/recipes.toml`; whether a piece may be worn is the item's own
Attack or Defence requirement (`inventory::meets_requirement`), not the recipe's.

| Recipe | Blacksmithing | Copper Bars | XP | XP per bar | Learned | Worn at |
|---|---|---|---|---|---|---|
| Flimsy Chain Bracers | 1 | 1 | 16 | 16 | known | any |
| Rough Copper Vest | 1 | 2 | 36 | 18 | known | Defence 2 |
| Copper Dagger | 1 | 2 | 36 | 18 | `scrap` quest | Attack 6 |
| Copper Mace | 5 | 3 | 60 | 20 | known | Attack 4 |
| Copper Chain Vest | 10 | 4 | 84 | 21 | known | Defence 5 |

Against RuneScape's curve (level 5 at 388 XP, level 10 at 1,154) a hero smithing the best recipe
each time needs about 22 bars for Blacksmithing 5 and about 61 for Blacksmithing 10. The earlier
book (6-bar daggers at 25 XP, 6-bar maces at 40, an 8-bar chain vest at 65) needed 96 and 216. A
`HEARTHMOOR_AUTOQUEST` and `HEARTHMOOR_AUTOCRAFT` run of the Northshire chain (seeds 42 and 7, 16x)
buys the pick about three and a half game minutes in, reaches Mining 5 just past the middle and
Blacksmithing 5 about two game minutes before the last quest is handed in (23 game minutes in all),
with 22-23 ore mined from 13-14 veins and no deaths.

### Herbalism

Wild herbs (`content/nodes.toml`) — Peacebloom, Silverleaf and Earthroot — are gathered bare-handed
(no tool required) with a 2-second Herb Gathering cast, 1 herb per node (1–2 for Earthroot), 22.5
Herbalism XP per herb, and a 60-second respawn. The zone file carries three exported herb spots to
the west; 15 outdoor `[[node_spawn]]` placements in `nodes.toml` sit along the Northshire quest path
(wolf treeline, road east, Echo Ridge outskirts, and the vineyard). Gathering trains the node's own
skill (`Mining` from veins, `Herbalism` from herbs), and the Skills panel displays all seven skills
(including `Herbalism` and `Alchemy`). Against RuneScape's curve (level 5 at 388 XP), a
`HEARTHMOOR_AUTOQUEST` + `HEARTHMOOR_AUTOCRAFT` run (`HEARTHMOOR_SEED=42`, 16×) gathers 19 herbs
along the 21-minute chain and reaches Herbalism 5 at 13.8 game minutes alongside Mining 5 (11.2 min)
and Blacksmithing 5 (15.4 min).

### Alchemy

Low-level Alchemy needs no station: press `K` anywhere to open the crafting panel (which lists only
recipes usable where you stand — station-less Alchemy anywhere, plus Forge and Anvil tabs when
standing beside them). Brother Danil sells Empty Vials in stacks of 5 for 20 copper (4 copper each).
All three starter recipes in `content/recipes.toml` are known from the start:

| Recipe | Alchemy | Reagents | XP | Learned |
|---|---|---|---|---|
| Minor Healing Potion | 1 | 1 Peacebloom, 1 Silverleaf, 1 Empty Vial | 38 | known |
| Elixir of Minor Defense | 1 | 2 Silverleaf, 1 Empty Vial | 42 | known |
| Elixir of Lion's Strength | 1 | 1 Earthroot, 1 Silverleaf, 1 Empty Vial | 50 | known |

Against RuneScape's curve (level 5 at 388 XP), about 10 brews from herbs gathered along the
Northshire quest path reach Alchemy 5 without grinding. In `HEARTHMOOR_AUTOQUEST` +
`HEARTHMOOR_AUTOCRAFT` runs (16×, seeds 42 and 7), the bot buys Empty Vials from Brother Danil when
carrying herbs for a brew, brews 12–16 potions and elixirs (reaching Alchemy 5 at 15.2 and 24.3 game
minutes), keeps 2 healing potions in the pack, drinks below 40% health in quest fights, and drinks
elixirs before fighting Garrick Padfoot.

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

A Blacksmith has a second road, with no money in it. At an Anvil the crafting panel (`K`, or click
the Anvil) has a **Repair** tab listing each *worn* item that has lost durability, with the bars it
takes, the Blacksmithing level it asks, and a button per item plus one to repair all. The rules
are data in `content/repair.toml`:

- **Bars.** The vanilla repair price above (what the armorer would charge) divided by
  `copper_per_bar` (20), rounded up, at least 1 bar. Repair all sums the copper of everything it
  mends and turns that into bars once, so lightly worn pieces don't cost a bar apiece. The bar is
  a Copper Bar.
- **Gate.** Blacksmithing level `ceil(item level / 2)`, at least 1, plus an extra by kind:
  weapons +1, shields +1, mail +1, plate +2; cloth, leather and anything else +0. Repair all
  mends what the hero's level allows and names the rest; one refused item changes nothing.
- **XP.** 8 Blacksmithing XP for every bar spent (smithing pays 16-21 a bar, so it stays the way
  to level).
- All or nothing: with too few bars for the whole request nothing is mended and no bar is spent.
  The purse is untouched. The item comes back to full durability, as at the armorer.

The armorer is unchanged.

## Test switches

`hearthmoor-game/src/devrun.rs` drives unattended runs:

- `HEARTHMOOR_AUTOQUEST=1` plays the whole chain: it talks, accepts, fights what each objective
  asks, rests when hurt and hands quests in. It wears each reward, and pictures the bags and the
  character window before and after. Fighters an elite foe calls to its side are cut down first.
  Against an elite foe's mechanics it plays them like a player who watches the bar: it Dazes a
  heavy strike's wind-up (holding its Daze and the resource for it as the next one nears, and not
  minding whom an area Daze wakes), holds its bleed (off cooldown, its cost saved) as a bandage
  nears, stays on him through the mark and lays the bleed on the bandage as he binds, and cuts down the fighters the foe calls first.
- `HEARTHMOOR_NAIVE=1` plays the same bot without that, for measuring what the mechanics ask (never
  for a real run): against an elite foe with mechanics it mashes every ability that is ready and
  affordable in slot order, holds nothing back, and never turns on the fighters the foe calls.
  `HEARTHMOOR_NAIVE=2` mashes the same way but still cuts the called fighters down first, so it
  isolates the heavy strike and the bandage from the adds. With `HEARTHMOOR_SHOTS` the bot pictures
  the first wind-up and the first bandage (`windup.png`, `bandage.png`).
- `HEARTHMOOR_EXIT_WHEN_DONE=1` quits when the chain is done.
- `HEARTHMOOR_AUTOCRAFT=1` plays the trades, with `HEARTHMOOR_AUTOQUEST=1` or alone. It buys a
  Mining Pick from a vendor once the purse allows (alone, it first fights and loots the copper, and
  sells junk toward it), mines the veins and gathers the herbs within 45 yards of its quest (any
  within 400 yards alone) through the real gathering cast, smelts at the Forge and smiths the best
  known recipe at the Anvil through the crafting panel's own `craft::craft_recipe`, buys Empty Vials
  from Brother Danil when it has herbs for a brew, brews potions and elixirs anywhere (healing
  potions first, keeping 2 in the pack, then elixirs), drinks a healing potion below 40% health in
  quest fights and an elixir before a named or elite fight, wears what it may through the stock bag,
  and sells the spare pieces. After a death it walks to the Anvil and mends the worn gear with
  bars when it has them and the Blacksmithing level (`bot: craft: anvil repair: ...` says the
  pieces, bars and XP; this errand comes before brewing and before buying the pick). Taken quests
  steer it: bars and herbs a `deliver` goal will take are held back from smithing and brewing, a
  `craft` goal's recipe is made ahead of the best-XP one, and a deliver goal owed bars sends it to
  smelt what ore it has. With the quest bot it goes out only between that bot's steps, and
  gives an errand up when something chases the hero. The log has `bot: craft: ...` lines per errand
  and `bot: milestone Mining 5 at ...` (also Mining 10, Blacksmithing 5 and 10, Herbalism 5 and 10,
  Alchemy 5 and 10).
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
- `HEARTHMOOR_AUTOFIGHT=1` fights whatever is nearest, and drinks a carried healing potion below
  40% health.
- `HEARTHMOOR_GIVE=<key>:<count>[,...]` gives items into the backpack once the world is up (for
  example `HEARTHMOOR_GIVE=minor_healing_potion:2,elixir_of_lions_strength:1`).
- `HEARTHMOOR_OPEN=1` opens the bags and the character window ten seconds in.
- `HEARTHMOOR_TIP=1` pictures the stock tooltips of the worn chest and legs (`tip_chest.png`,
  `tip_legs.png` in `HEARTHMOOR_SHOTS`) a few seconds after an item set bonus comes on.
- `HEARTHMOOR_KIT=warrior|rogue` (default `warrior`) sets the hero's kit once the world is up, through
  the Skills panel's own swap (`HeroState::switch_kit`); the log says `hearthmoor: hero kit <id>`.
  With `HEARTHMOOR_AUTOQUEST` the bot plays whichever kit it has from the abilities' data alone (a
  bleed first, then setups like Gouge before payoff builders like Sinister Strike, a finisher once
  its target holds three stacks it consumes or two on a foe it hits harder, the kit's quickest blow
  otherwise), presses only through
  the same press path, and *holds* the resource for the ability it wants rather than spend it on a
  lesser one. The chain's `use` objectives name Warrior abilities (Heroic Strike, Thunder Clap), so
  a Rogue bot swaps kit out of combat while one is open (`bot: swaps kit to ...`) and back after.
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
  below. `1` means `target/balance/`. With `HEARTHMOOR_AUTOCRAFT` alone it writes the run file at
  `HEARTHMOOR_MAX_S` (`completed` 0).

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
  `repair_copper` (all copper spent: the repair bills, and with `HEARTHMOOR_AUTOCRAFT` the pick's
  81 and Empty Vials). With `HEARTHMOOR_AUTOCRAFT` the row gains `ore_mined`, `veins_mined`,
  `bars_smelted`, `items_crafted`, `items_equipped` (kinds of crafted piece worn), `pick_bought_s`,
  `mining_5_s`, `mining_10_s`, `blacksmithing_5_s`, `blacksmithing_10_s`, `herbs_gathered`,
  `herbalism_5_s`, `herbalism_10_s`, `potions_brewed`, `potions_drunk`, `alchemy_5_s` and
  `alchemy_10_s`: game seconds from the run clock's start to each milestone, empty when not
  reached. The columns are always in the header, and empty without the craft bot, so
  `scripts/balance-report.py` reads either.

The log says `balance: run <stamp> clock started`, a `balance: quest ...` line per hand-in and
`balance: wrote ...` at the end; a run is valid when it has all of them and `bot: every quest is
done`.

`scripts/balance-run.ps1 -Runs N [-Speed X] [-Parallel P] [-Seed S] [-Profile dev|play] [-NoBuild] [-Kit warrior,rogue]`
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
