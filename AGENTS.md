# benilla

A from-scratch World of Warcraft 1.12.1 client in Rust and Bevy. The reference client is the
spec: benilla is a faithful, modern implementation of it, not a place to get creative.

Read, in this order:

1. `docs/METHOD.md` — the rules and how we work. Binding for every session.
2. `docs/MAP.md` — what is built right now, generated from the code. Orient here before
   touching anything.
3. `docs/CONTRIBUTING.md` — what gets in and how a change is judged.
4. `docs/REVIEWING.md` — how a pull request is reviewed, before you review one or ask for a
   review of yours.

What the real client does comes from [benilla-re](https://github.com/benilla-dev/benilla-re), the
reverse engineering of 1.12.1, before you build: clone it beside this repo and grep it, or look an
address up at `https://benilla-dev.github.io/benilla-re/?0x5e6853`. `docs/CONTRIBUTING.md`, "The
reference", says how to read it and what to do when it has a gap.

The rest of the root is code and data: `crates/` the workspace, `reference/` benilla-re's
tables vendored at a pinned commit, which the tests check against, `scripts/` the gates and
instruments, `third_party/` vendored code.

@docs/METHOD.md

## Hearthmoor

`crates/hearthmoor-game` (run by `crates/hearthmoor`) is Hearthmoor: a top-down RPG on this
client, with Hearthmoor standing in for the server. Its own guide is `docs/HEARTHMOOR.md`. These
rules are the owner's decisions and bind every agent working on it:

- **Personal only.** It uses Blizzard assets from the owner's own 1.12.1 client and VMaNGOS data,
  and is never sold or distributed. Don't propose store listings, public releases, outside
  testers or ports to original assets. Keep the client (`WoW/`), `hearthmoor-data/` and saves
  out of git: this repository is public.
- **Combat.** Only white swings are automatic; every ability fires only when pressed. Auto-cast
  may return later, but must always be less efficient than pressing. Skills (Attack, Strength,
  Defence, 1-99) are separate from abilities, which unlock at skill levels. Each new ability
  builds on an earlier one's effect (Thunder Clap dazes; Heroic Strike hits a dazed foe harder).
- **Death penalty.** Death costs durability, not money: 10% from every worn item; broken gear
  gives nothing until it is repaired. An armorer repairs it for money at vanilla's price for its
  level, type and quality. A Blacksmith can instead repair worn gear at an anvil by spending
  metal bars (Copper Bars at first): the bar cost is that same vanilla price turned into bars
  (`content/repair.toml`; repairing several items at once sums their price first), the item's
  level and type gate it by Blacksmithing level (plate, mail and weapons ask more than cloth and
  leather), and every repair trains Blacksmithing.

Gates before a commit: `cargo fmt -p hearthmoor-game`, `cargo clippy -p hearthmoor-game
--all-targets -- -D warnings` (add `-p benilla-app` when it changes), `cargo test -p
hearthmoor-game`, `cargo build -p hearthmoor`. The game reaches the client only through
`benilla_app::host`; a game-only change rebuilds in seconds.

Zone data comes from the owner's local VMaNGOS database through `scripts/hearthmoor-export.ps1`
(run it from PowerShell; it only reads). The quest bot plays the zone unattended: see the
switches at the top of `crates/hearthmoor-game/src/devrun.rs` (`HEARTHMOOR_AUTOQUEST`,
`HEARTHMOOR_SPEED`, `HEARTHMOOR_MAX_S`, `HEARTHMOOR_DIE_AT`, ...), with `WOW_UNATTENDED=1
WOW_NOSOUND=1` and `BENILLA_HOME` pointed at a scratch folder so the real save is untouched.

Work happens on the `first-fight` branch. The roadmap is the owner's "Hearthmoor alpha plan".

Every session routes its work by `AGENT_ROUTING.md`: which model plans, implements, reviews and
writes text, and how children are briefed.
