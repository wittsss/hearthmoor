# Hearthmoor: pitch

**WoW's world, RuneScape's progression, played as a single-player top-down RPG.**

## What it is

Hearthmoor is a personal, non-commercial game. It runs offline on the owner's own WoW 1.12.1 client and VMaNGOS data, with Hearthmoor standing in for the server. It is never sold or distributed.

## Pillars

### 1. The world you remember

Real vanilla zones, NPCs and quests.

- We do: load Northshire's creatures, people and spawns from the owner's VMaNGOS data.
- We do: roll vanilla loot tables, and show the items in the stock bags and tooltips.
- We do: run an eleven-quest chain in Northshire, ending at the boss Garrick Padfoot.
- We don't: use original quest text. Hearthmoor writes its own quests.
- We don't: run a server or simulate the world. Everything is local.
- We don't: drop items the client cannot show. The loot code skips them.

### 2. Progress you can see

Skills from 1 to 99, unlocks at set levels, and gear that changes the fight.

- We do: train Melee, Defence, Heroic Strike and Thunder Clap from 1 to 99. Every point of damage trains the skill that landed it.
- We do: teach Thunder Clap through a quest that asks for Melee 5.
- We do: count worn gear in each swing and each blow. Weapon damage adds to swings, and armor softens blows.
- We don't: fire abilities on their own. Only white swings are automatic.
- We don't: hand out abilities for free. The player earns each one through a quest.
- We don't: craft yet. Mining and Blacksmithing are alpha scope, and no crafting exists in the code today.

### 3. Short, satisfying sessions

A quest, a level or a crafted item in every 15 minutes of play.

- We do: walk by click, fight by Tab, and loot a sparkling corpse with one Shift-click.
- We do: sell to vendors, and have an armorer repair gear at vanilla's price.
- We do: point a gold label at the next foe or person the quest log wants.
- We don't: lose money on death. Death costs durability.
- We don't: keep a broken item working. It adds nothing until repaired.
- We don't: make the player wait on a server. There is no network.

## Design rules

- Only white swings are automatic. Every ability fires only when pressed.
- Skills are separate from abilities. Abilities unlock at skill levels.
- Each new ability builds on an earlier one's effect. Thunder Clap dazes, and Heroic Strike hits a dazed foe harder. The daze is planned and not yet in the code.
- Death costs durability, not money: 10% from every worn item. An armorer repairs it at vanilla's price.

## Alpha scope

These are targets for the alpha.

- 3 to 5 hours of content: Northshire and Elwynn Forest.
- Warrior and Rogue kits, both playable through all content. Kits share the combat skills. No class is locked.
- 5 to 7 skills: Attack, Strength, Defence, Mining, Blacksmithing, and up to two more.
- Loot, a vendor and crafting all work.
- Saves from version 0.1 load in every later build.
- A launch reaches Northshire in under 2 minutes.
- No crash in a 2-hour session.

## Not before alpha

- Multiplayer.
- New art.
- Zones past Elwynn Forest.
- Ranged and Magic.
