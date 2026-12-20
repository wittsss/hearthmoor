//! The hero's belongings, kept as a 1.12 server keeps a player's: one array of slots, 0-18 the
//! equipment, 19-22 the bag slots, 23-38 the backpack (vmangos `EquipmentSlots`, `InventorySlots`
//! and `InventoryPackSlots`). The rules are the server's for what Northshire's items need: which
//! slot an `InventoryType` goes in, swaps, auto-equip, auto-store, destroy and adding a reward. A
//! refusal is vmangos's `InventoryResult` code, which the client turns into its own error line.
//! [`super::realm`] answers the client's requests with these and streams the result back.

use super::data::ItemDef;
use super::skills::{Skill, Skills};

/// Slots in the player array that Hearthmoor uses: equipment, bag slots, backpack.
pub(super) const SLOTS: usize = 39;
/// The first backpack slot (`INVENTORY_SLOT_ITEM_START`).
pub(super) const PACK_FIRST: u8 = 23;
/// One past the equipment (`EQUIPMENT_SLOT_END`).
pub(super) const EQUIP_END: u8 = 19;
pub(super) const MAIN_HAND: u8 = 15;
pub(super) const OFF_HAND: u8 = 16;
/// The player array's bag number on the wire (`INVENTORY_SLOT_BAG_0`).
pub(super) const BAG_PLAYER: u8 = 255;

/// `HIGHGUID_ITEM`.
const HIGH_ITEM: u64 = 0x4000 << 48;

/// `InventoryResult` codes, as vmangos `ItemDefines.h` numbers them.
pub(super) mod err {
    pub(in super::super) const LEVEL: u8 = 1;
    pub(in super::super) const WRONG_SLOT: u8 = 3;
    pub(in super::super) const TWO_HANDED_EQUIPPED: u8 = 13;
    pub(in super::super) const NOT_EQUIPPABLE: u8 = 20;
    pub(in super::super) const CANT_SWAP: u8 = 21;
    pub(in super::super) const SLOT_EMPTY: u8 = 22;
    pub(in super::super) const NOT_FOUND: u8 = 23;
    pub(in super::super) const TOO_FEW_TO_SPLIT: u8 = 26;
    pub(in super::super) const INVENTORY_FULL: u8 = 50;
}

/// `InventoryType`s Hearthmoor equips.
mod inv_type {
    pub(super) const TWO_HAND: u32 = 17;
    pub(super) const SHIELD: u32 = 14;
    pub(super) const HOLDABLE: u32 = 23;
    pub(super) const OFF_HAND: u32 = 22;
}

/// One item in a slot: its object's guid, its template and its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stack {
    pub(super) guid: u64,
    pub(super) entry: u32,
    pub(super) count: u32,
    /// Durability points lost; the item is broken when they reach its `max_durability`.
    pub(super) lost: u32,
}

/// The skill and level required to equip an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Requirement {
    pub(super) skill: Skill,
    pub(super) level: u32,
}

/// Skill requirement derived from an item's class and `required_level`.
///
/// Weapons (excluding miscellaneous tools like the Mining Pick) require [`Skill::Attack`];
/// armor and shields (excluding cosmetic shirts and tabards) require [`Skill::Defence`].
/// Level 0 and level 1 items have no skill gate so starting gear and entry rewards never lock out
/// a fresh hero.
pub(super) fn requirement(d: &ItemDef) -> Option<Requirement> {
    if d.required_level <= 1 {
        return None;
    }
    match d.class {
        // Weapon (class 2), excluding miscellaneous tools (subclass 14, e.g. Mining Pick).
        2 if d.subclass != 14 => Some(Requirement {
            skill: Skill::Attack,
            level: d.required_level,
        }),
        // Armor and shields (class 4), excluding cosmetic shirts (4) and tabards (19).
        4 if !matches!(d.inventory_type, 4 | 19) => Some(Requirement {
            skill: Skill::Defence,
            level: d.required_level,
        }),
        _ => None,
    }
}

/// Whether the hero's skills meet `d`'s equipment requirement.
pub(super) fn meets_requirement(d: &ItemDef, skills: &Skills) -> Result<(), Requirement> {
    if let Some(req) = requirement(d) {
        if skills.level(req.skill) < req.level {
            return Err(req);
        }
    }
    Ok(())
}

/// A refusal: the `InventoryResult` and, for a skill/level refusal, what it asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Refused {
    pub(super) code: u8,
    pub(super) required_level: Option<u32>,
    pub(super) required: Option<Requirement>,
}

impl Refused {
    pub(super) fn code(code: u8) -> Self {
        Self {
            code,
            required_level: None,
            required: None,
        }
    }
}

/// What an operation did to the item objects, beyond moving them: new ones to create, gone ones
/// to destroy, and stacks whose count changed.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub(super) created: Vec<(u8, Stack)>,
    pub(super) destroyed: Vec<u64>,
    pub(super) recounted: Vec<Stack>,
}

/// A worn-out item: its stats count for nothing until it is repaired.
pub(super) fn broken(st: &Stack, d: &ItemDef) -> bool {
    d.max_durability > 0 && st.lost >= d.max_durability
}

/// The equipment slots an `InventoryType` may go in, best first (vmangos
/// `Player::FindEquipSlot`), for a hero who cannot dual-wield yet.
pub(super) fn slots_for(inventory_type: u32) -> &'static [u8] {
    match inventory_type {
        1 => &[0],
        2 => &[1],
        3 => &[2],
        4 => &[3],
        5 | 20 => &[4],
        6 => &[5],
        7 => &[6],
        8 => &[7],
        9 => &[8],
        10 => &[9],
        11 => &[10, 11],
        12 => &[12, 13],
        16 => &[14],
        13 | 17 | 21 => &[MAIN_HAND],
        14 | 22 | 23 => &[OFF_HAND],
        15 | 25 | 26 | 28 => &[17],
        19 => &[18],
        _ => &[],
    }
}

fn def(defs: &[ItemDef], entry: u32) -> Option<&ItemDef> {
    defs.iter().find(|d| d.entry == entry)
}

fn is_pack(slot: u8) -> bool {
    (PACK_FIRST..SLOTS as u8).contains(&slot)
}

fn is_equip(slot: u8) -> bool {
    slot < EQUIP_END
}

#[derive(Debug, Clone)]
pub(super) struct Inventory {
    slots: [Option<Stack>; SLOTS],
    next_guid: u64,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [None; SLOTS],
            next_guid: 1,
        }
    }
}

impl Inventory {
    /// The item in `slot`.
    pub(super) fn get(&self, slot: u8) -> Option<Stack> {
        self.slots.get(usize::from(slot)).copied().flatten()
    }

    /// Every occupied slot.
    pub(super) fn items(&self) -> impl Iterator<Item = (u8, Stack)> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (i as u8, s)))
    }

    /// Every equipped item.
    pub(super) fn equipped(&self) -> impl Iterator<Item = (u8, Stack)> + '_ {
        self.items().filter(|(s, _)| is_equip(*s))
    }

    fn mint(&mut self, entry: u32, count: u32) -> Stack {
        let guid = HIGH_ITEM | self.next_guid;
        self.next_guid += 1;
        Stack {
            guid,
            entry,
            count,
            lost: 0,
        }
    }

    /// Puts a new item straight into `slot`, as a saved game or the starting kit does.
    pub(super) fn place(&mut self, slot: u8, entry: u32, count: u32) -> Option<Stack> {
        let cell = self.slots.get_mut(usize::from(slot))?;
        if cell.is_some() {
            return None;
        }
        let guid = HIGH_ITEM | self.next_guid;
        self.next_guid += 1;
        let s = Stack {
            guid,
            entry,
            count: count.max(1),
            lost: 0,
        };
        *cell = Some(s);
        Some(s)
    }

    fn free_pack_slot(&self) -> Option<u8> {
        (PACK_FIRST..SLOTS as u8).find(|s| self.get(*s).is_none())
    }

    /// Adds `count` of `entry` to the backpack, onto a stack of it first (vmangos `StoreNewItem`).
    pub(super) fn add(
        &mut self,
        defs: &[ItemDef],
        entry: u32,
        count: u32,
    ) -> Result<Change, Refused> {
        let d = def(defs, entry).ok_or(Refused::code(err::NOT_FOUND))?;
        let max = d.stackable.max(1);
        let mut left = count.max(1);
        let mut change = Change::default();
        // Room first, so a refusal changes nothing.
        let room: u32 = (PACK_FIRST..SLOTS as u8)
            .map(|s| match self.get(s) {
                None => max,
                Some(st) if st.entry == entry => max.saturating_sub(st.count),
                Some(_) => 0,
            })
            .sum();
        if room < left {
            return Err(Refused::code(err::INVENTORY_FULL));
        }
        for s in PACK_FIRST..SLOTS as u8 {
            if left == 0 {
                break;
            }
            if let Some(st) = self.slots[usize::from(s)].as_mut() {
                if st.entry == entry && st.count < max {
                    let n = left.min(max - st.count);
                    st.count += n;
                    left -= n;
                    change.recounted.push(*st);
                }
            }
        }
        while left > 0 {
            let s = self
                .free_pack_slot()
                .ok_or(Refused::code(err::INVENTORY_FULL))?;
            let n = left.min(max);
            let st = self.mint(entry, n);
            self.slots[usize::from(s)] = Some(st);
            change.created.push((s, st));
            left -= n;
        }
        Ok(change)
    }

    /// Whether `entry` may go in equipment slot `slot` for a hero with `skills`.
    fn fits(defs: &[ItemDef], entry: u32, slot: u8, skills: &Skills) -> Result<(), Refused> {
        let d = def(defs, entry).ok_or(Refused::code(err::NOT_FOUND))?;
        let slots = slots_for(d.inventory_type);
        if slots.is_empty() {
            return Err(Refused::code(err::NOT_EQUIPPABLE));
        }
        if !slots.contains(&slot) {
            return Err(Refused::code(err::WRONG_SLOT));
        }
        if let Err(req) = meets_requirement(d, skills) {
            return Err(Refused {
                code: err::LEVEL,
                required_level: Some(req.level),
                required: Some(req),
            });
        }
        Ok(())
    }

    fn inventory_type(defs: &[ItemDef], entry: u32) -> u32 {
        def(defs, entry).map_or(0, |d| d.inventory_type)
    }

    /// `CMSG_SWAP_INV_ITEM` within the player array: a move onto an empty slot, a swap, or a merge
    /// onto a stack of the same item.
    pub(super) fn swap(
        &mut self,
        defs: &[ItemDef],
        src: u8,
        dst: u8,
        skills: &Skills,
    ) -> Result<Change, Refused> {
        let valid = |s: u8| is_equip(s) || is_pack(s);
        if !valid(src) || !valid(dst) {
            return Err(Refused::code(err::WRONG_SLOT));
        }
        let moving = self.get(src).ok_or(Refused::code(err::SLOT_EMPTY))?;
        if src == dst {
            return Ok(Change::default());
        }
        let there = self.get(dst);
        if is_equip(dst) {
            Self::fits(defs, moving.entry, dst, skills)?;
        }
        if let (true, Some(t)) = (is_equip(src), there) {
            Self::fits(defs, t.entry, src, skills)?;
        }
        // Two hands or a hand each: a shield waits for a two-hander to come off, and a two-hander
        // takes the off hand into the pack (vmangos `CanEquipItem`, `EquipItem`).
        let mut change = Change::default();
        let moving_type = Self::inventory_type(defs, moving.entry);
        if dst == OFF_HAND
            && matches!(
                moving_type,
                inv_type::SHIELD | inv_type::HOLDABLE | inv_type::OFF_HAND
            )
        {
            if let Some(mh) = self.get(MAIN_HAND) {
                if Self::inventory_type(defs, mh.entry) == inv_type::TWO_HAND && src != MAIN_HAND {
                    return Err(Refused::code(err::TWO_HANDED_EQUIPPED));
                }
            }
        }
        let mut unequip_off = false;
        if dst == MAIN_HAND && moving_type == inv_type::TWO_HAND && self.get(OFF_HAND).is_some() {
            // The off hand goes where the two-hander came from if that is the pack and frees,
            // else to a free pack slot.
            let room = if is_pack(src) && there.is_none() {
                true
            } else {
                self.free_pack_slot().is_some()
            };
            if !room {
                return Err(Refused::code(err::INVENTORY_FULL));
            }
            unequip_off = true;
        }
        match there {
            Some(t) if t.entry == moving.entry && is_pack(dst) && is_pack(src) => {
                let max = def(defs, t.entry).map_or(1, |d| d.stackable.max(1));
                if max > 1 && t.count < max {
                    let n = moving.count.min(max - t.count);
                    let merged = Stack {
                        count: t.count + n,
                        ..t
                    };
                    self.slots[usize::from(dst)] = Some(merged);
                    change.recounted.push(merged);
                    if n == moving.count {
                        self.slots[usize::from(src)] = None;
                        change.destroyed.push(moving.guid);
                    } else {
                        let rest = Stack {
                            count: moving.count - n,
                            ..moving
                        };
                        self.slots[usize::from(src)] = Some(rest);
                        change.recounted.push(rest);
                    }
                    return Ok(change);
                }
                self.slots.swap(usize::from(src), usize::from(dst));
            }
            _ => self.slots.swap(usize::from(src), usize::from(dst)),
        }
        if unequip_off {
            let off = self.slots[usize::from(OFF_HAND)].take();
            let to = if is_pack(src) && self.get(src).is_none() {
                Some(src)
            } else {
                self.free_pack_slot()
            };
            if let Some(to) = to {
                self.slots[usize::from(to)] = off;
            }
        }
        Ok(change)
    }

    /// `CMSG_AUTOEQUIP_ITEM`: into the first free slot the item fits, else the first it fits.
    pub(super) fn auto_equip(
        &mut self,
        defs: &[ItemDef],
        src: u8,
        skills: &Skills,
    ) -> Result<Change, Refused> {
        let moving = self.get(src).ok_or(Refused::code(err::SLOT_EMPTY))?;
        let slots = slots_for(Self::inventory_type(defs, moving.entry));
        let Some(&first) = slots.first() else {
            return Err(Refused::code(err::NOT_EQUIPPABLE));
        };
        if slots.contains(&src) {
            return Err(Refused::code(err::CANT_SWAP));
        }
        let dst = slots
            .iter()
            .copied()
            .find(|s| self.get(*s).is_none())
            .unwrap_or(first);
        self.swap(defs, src, dst, skills)
    }

    /// `CMSG_AUTOSTORE_BAG_ITEM` into the backpack: the first free pack slot.
    pub(super) fn auto_store(&mut self, src: u8) -> Result<Change, Refused> {
        self.get(src).ok_or(Refused::code(err::SLOT_EMPTY))?;
        if is_pack(src) {
            return Ok(Change::default());
        }
        let dst = self
            .free_pack_slot()
            .ok_or(Refused::code(err::INVENTORY_FULL))?;
        self.slots.swap(usize::from(src), usize::from(dst));
        Ok(Change::default())
    }

    /// `CMSG_DESTROYITEM`: `count` 0, or the whole stack, takes the item away.
    pub(super) fn destroy(&mut self, slot: u8, count: u32) -> Result<Change, Refused> {
        let st = self.get(slot).ok_or(Refused::code(err::SLOT_EMPTY))?;
        let mut change = Change::default();
        if count == 0 || count >= st.count {
            self.slots[usize::from(slot)] = None;
            change.destroyed.push(st.guid);
        } else {
            let rest = Stack {
                count: st.count - count,
                ..st
            };
            self.slots[usize::from(slot)] = Some(rest);
            change.recounted.push(rest);
        }
        Ok(change)
    }

    /// Consumes one item from a backpack slot (`PACK_FIRST..SLOTS`), returning its entry and the
    /// object changes to stream back to the client.
    pub(super) fn consume_one(&mut self, slot: u8) -> Result<(u32, Change), Refused> {
        if !is_pack(slot) {
            return Err(Refused::code(err::WRONG_SLOT));
        }
        let st = self.get(slot).ok_or(Refused::code(err::SLOT_EMPTY))?;
        let change = self.destroy(slot, 1)?;
        Ok((st.entry, change))
    }

    /// `CMSG_SPLIT_ITEM` within the player array: part of a stack onto an empty slot.
    pub(super) fn split(&mut self, src: u8, dst: u8, count: u32) -> Result<Change, Refused> {
        let st = self.get(src).ok_or(Refused::code(err::SLOT_EMPTY))?;
        if count == 0 || count >= st.count {
            return Err(Refused::code(err::TOO_FEW_TO_SPLIT));
        }
        if !is_pack(dst) || self.get(dst).is_some() {
            return Err(Refused::code(err::CANT_SWAP));
        }
        let rest = Stack {
            count: st.count - count,
            ..st
        };
        self.slots[usize::from(src)] = Some(rest);
        let new = self.mint(st.entry, count);
        self.slots[usize::from(dst)] = Some(new);
        Ok(Change {
            created: vec![(dst, new)],
            destroyed: Vec::new(),
            recounted: vec![rest],
        })
    }

    /// The slot holding the item `guid`.
    pub(super) fn slot_of(&self, guid: u64) -> Option<u8> {
        self.items().find(|(_, s)| s.guid == guid).map(|(i, _)| i)
    }

    /// Whether anything in the array is `entry`.
    #[cfg(test)]
    pub(super) fn holds(&self, entry: u32) -> bool {
        self.has_item(entry)
    }

    /// Total count of `entry` across backpack slots (`PACK_FIRST..SLOTS`).
    #[allow(dead_code)] // waiting for gathering/crafting (2b-gather, 2b-craft)
    pub(super) fn count_of(&self, entry: u32) -> u32 {
        (PACK_FIRST..SLOTS as u8)
            .filter_map(|s| self.get(s))
            .filter(|st| st.entry == entry)
            .fold(0u32, |acc, st| acc.saturating_add(st.count))
    }

    /// Whether `entry` is present anywhere in worn or backpack slots (`0..SLOTS`).
    #[allow(dead_code)] // waiting for gathering/crafting (2b-gather, 2b-craft)
    pub(super) fn has_item(&self, entry: u32) -> bool {
        self.items().any(|(_, s)| s.entry == entry)
    }

    /// Atomically removes `count` of `entry` across backpack slots (`PACK_FIRST..SLOTS`),
    /// returning the object changes to stream back to the client. Returns `None` without mutating
    /// if the backpack holds fewer than `count`.
    #[allow(dead_code)] // waiting for crafting (2b-craft)
    pub(super) fn remove_entry_change(&mut self, entry: u32, count: u32) -> Option<Change> {
        if count == 0 {
            return Some(Change::default());
        }
        if self.count_of(entry) < count {
            return None;
        }
        let mut left = count;
        let mut change = Change::default();
        for s in PACK_FIRST..SLOTS as u8 {
            if left == 0 {
                break;
            }
            let Some(st) = self.slots[usize::from(s)] else {
                continue;
            };
            if st.entry != entry {
                continue;
            }
            if st.count <= left {
                left -= st.count;
                self.slots[usize::from(s)] = None;
                change.destroyed.push(st.guid);
            } else {
                let rest = Stack {
                    count: st.count - left,
                    ..st
                };
                self.slots[usize::from(s)] = Some(rest);
                change.recounted.push(rest);
                left = 0;
            }
        }
        Some(change)
    }

    /// Atomically removes `count` of `entry` across backpack slots (`PACK_FIRST..SLOTS`).
    /// Returns `false` without mutating if the backpack holds fewer than `count`.
    #[allow(dead_code)] // waiting for crafting (2b-craft)
    pub(super) fn remove_entry(&mut self, entry: u32, count: u32) -> bool {
        self.remove_entry_change(entry, count).is_some()
    }

    /// Armor of everything worn and not broken.
    pub(super) fn armor(&self, defs: &[ItemDef]) -> u32 {
        self.equipped()
            .filter_map(|(_, s)| def(defs, s.entry).filter(|d| !broken(&s, d)))
            .map(|d| d.armor)
            .sum()
    }

    /// The main-hand weapon's average swing damage, 0 bare-handed or with it broken.
    pub(super) fn weapon_damage(&self, defs: &[ItemDef]) -> f32 {
        self.get(MAIN_HAND)
            .and_then(|s| def(defs, s.entry).filter(|d| !broken(&s, d)))
            .map_or(0.0, |d| (d.dmg_min + d.dmg_max) / 2.0)
    }

    /// Sets the points an item has lost, as a saved game had them.
    pub(super) fn set_lost(&mut self, slot: u8, lost: u32) {
        if let Some(Some(st)) = self.slots.get_mut(usize::from(slot)) {
            st.lost = lost;
        }
    }

    /// Takes `share` of its maximum durability from every worn item that has durability, at
    /// least a point each (vmangos `DurabilityLossAll`, 10% on death); the items that changed.
    pub(super) fn wear(&mut self, defs: &[ItemDef], share: f32) -> Vec<Stack> {
        let mut worn = Vec::new();
        for slot in 0..EQUIP_END {
            let Some(st) = self.slots[usize::from(slot)].as_mut() else {
                continue;
            };
            let max = def(defs, st.entry).map_or(0, |d| d.max_durability);
            if max == 0 || st.lost >= max {
                continue;
            }
            let loss = ((max as f32 * share) as u32).max(1);
            st.lost = (st.lost + loss).min(max);
            worn.push(*st);
        }
        worn
    }

    /// Mends an item fully; the stack as it now is, `None` when it had nothing to mend.
    pub(super) fn mend(&mut self, slot: u8) -> Option<Stack> {
        let st = self.slots.get_mut(usize::from(slot))?.as_mut()?;
        if st.lost == 0 {
            return None;
        }
        st.lost = 0;
        Some(*st)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(entry: u32, inventory_type: u32, stackable: u32) -> ItemDef {
        ItemDef {
            entry,
            name: format!("item {entry}"),
            class: 4,
            subclass: 0,
            display: 1,
            quality: 1,
            flags: 0,
            buy_price: 0,
            sell_price: 0,
            inventory_type,
            item_level: 1,
            required_level: 0,
            max_count: 0,
            stackable,
            armor: 10,
            dmg_min: 2.0,
            dmg_max: 4.0,
            dmg_type: 0,
            delay_ms: 2000,
            block: 0,
            bonding: 0,
            material: 0,
            sheath: 0,
            max_durability: 0,
            container_slots: 0,
            description: String::new(),
            stats: Vec::new(),
            buy_count: 1,
        }
    }

    const SWORD: u32 = 1;
    const SHIELD: u32 = 2;
    const BRACERS: u32 = 3;
    const GREATSWORD: u32 = 4;
    const RING: u32 = 5;
    const JERKY: u32 = 6;
    const SWORD2: u32 = 7;

    fn defs() -> Vec<ItemDef> {
        let mut sword = item(SWORD, 21, 1);
        sword.class = 2;
        let mut greatsword = item(GREATSWORD, 17, 1);
        greatsword.class = 2;
        let mut sword2 = item(SWORD2, 13, 1);
        sword2.class = 2;
        vec![
            sword,
            item(SHIELD, 14, 1),
            item(BRACERS, 9, 1),
            greatsword,
            item(RING, 11, 1),
            item(JERKY, 0, 20),
            sword2,
        ]
    }

    fn fresh_skills() -> Skills {
        Skills::from_save(&super::super::save::SaveFile::default())
    }

    fn skills_at(skill: Skill, level: u32) -> Skills {
        let mut s = fresh_skills();
        let xp = super::super::skills::xp_for_level(level);
        if xp > 0 {
            s.add(skill, xp as f32);
        }
        assert_eq!(s.level(skill), level);
        s
    }

    #[test]
    fn a_reward_lands_in_the_first_free_pack_slot_and_stacks_after() {
        let d = defs();
        let mut inv = Inventory::default();
        let c = inv.add(&d, BRACERS, 1).unwrap();
        assert_eq!(c.created.len(), 1);
        assert_eq!(c.created[0].0, PACK_FIRST);
        inv.add(&d, JERKY, 15).unwrap();
        let c = inv.add(&d, JERKY, 10).unwrap();
        // Five onto the stack of fifteen, then a new stack of five.
        assert_eq!(c.recounted.len(), 1);
        assert_eq!(c.recounted[0].count, 20);
        assert_eq!(c.created[0].1.count, 5);
        assert_ne!(inv.get(PACK_FIRST).unwrap().guid, c.created[0].1.guid);
    }

    #[test]
    fn a_full_pack_refuses_and_changes_nothing() {
        let d = defs();
        let mut inv = Inventory::default();
        for _ in 0..16 {
            inv.add(&d, BRACERS, 1).unwrap();
        }
        let before = inv.items().count();
        assert_eq!(
            inv.add(&d, SHIELD, 1).unwrap_err().code,
            err::INVENTORY_FULL
        );
        assert_eq!(inv.items().count(), before);
    }

    #[test]
    fn auto_equip_wears_it_and_swaps_out_what_was_there() {
        let d = defs();
        let skills = fresh_skills();
        let mut inv = Inventory::default();
        inv.place(MAIN_HAND, SWORD, 1).unwrap();
        inv.add(&d, SWORD2, 1).unwrap();
        inv.auto_equip(&d, PACK_FIRST, &skills).unwrap();
        assert_eq!(inv.get(MAIN_HAND).unwrap().entry, SWORD2);
        assert_eq!(inv.get(PACK_FIRST).unwrap().entry, SWORD);
        inv.add(&d, BRACERS, 1).unwrap();
        inv.auto_equip(&d, PACK_FIRST + 1, &skills).unwrap();
        assert_eq!(inv.get(8).unwrap().entry, BRACERS);
        assert!(inv.get(PACK_FIRST + 1).is_none());
    }

    #[test]
    fn items_only_go_where_they_fit() {
        let d = defs();
        let skills = fresh_skills();
        let mut inv = Inventory::default();
        inv.add(&d, BRACERS, 1).unwrap();
        assert_eq!(
            inv.swap(&d, PACK_FIRST, 0, &skills).unwrap_err().code,
            err::WRONG_SLOT
        );
        inv.add(&d, JERKY, 1).unwrap();
        assert_eq!(
            inv.auto_equip(&d, PACK_FIRST + 1, &skills)
                .unwrap_err()
                .code,
            err::NOT_EQUIPPABLE
        );
        // Taking off a piece onto a slot holding something that cannot be worn there is refused.
        inv.swap(&d, PACK_FIRST, 8, &skills).unwrap();
        assert_eq!(
            inv.swap(&d, 8, PACK_FIRST + 1, &skills).unwrap_err().code,
            err::NOT_EQUIPPABLE
        );
        assert_eq!(
            inv.swap(&d, PACK_FIRST + 5, 8, &skills).unwrap_err().code,
            err::SLOT_EMPTY
        );
    }

    #[test]
    fn armor_requires_defence_and_weapons_require_attack() {
        let mut d = defs();
        // Armor (Bracers) requires Defence 5; Weapon (Sword2) requires Attack 6.
        d[2].required_level = 5;
        d[6].required_level = 6;
        let mut inv = Inventory::default();
        inv.add(&d, BRACERS, 1).unwrap();
        inv.add(&d, SWORD2, 1).unwrap();

        // High Attack alone does not unlock Defence-gated armor.
        let high_atk = skills_at(Skill::Attack, 10);
        let e = inv.auto_equip(&d, PACK_FIRST, &high_atk).unwrap_err();
        assert_eq!(
            (e.code, e.required_level, e.required),
            (
                err::LEVEL,
                Some(5),
                Some(Requirement {
                    skill: Skill::Defence,
                    level: 5,
                }),
            )
        );
        // Reaching Defence 5 unlocks the bracers even when Attack is 1.
        let def4 = skills_at(Skill::Defence, 4);
        assert_eq!(
            inv.auto_equip(&d, PACK_FIRST, &def4).unwrap_err().code,
            err::LEVEL
        );
        let def5 = skills_at(Skill::Defence, 5);
        assert!(inv.auto_equip(&d, PACK_FIRST, &def5).is_ok());

        // High Defence alone does not unlock Attack-gated weapon.
        let high_def = skills_at(Skill::Defence, 10);
        let e = inv.auto_equip(&d, PACK_FIRST + 1, &high_def).unwrap_err();
        assert_eq!(
            (e.code, e.required_level, e.required),
            (
                err::LEVEL,
                Some(6),
                Some(Requirement {
                    skill: Skill::Attack,
                    level: 6,
                }),
            )
        );
        // Attack 6 unlocks the weapon even when combat_level is still below 6.
        let atk6 = skills_at(Skill::Attack, 6);
        assert!(atk6.combat_level() < 6);
        assert!(inv.auto_equip(&d, PACK_FIRST + 1, &atk6).is_ok());
    }

    #[test]
    fn tools_shirts_and_level_one_items_have_no_skill_gate() {
        let mut lvl1_sword = item(10, 21, 1);
        lvl1_sword.class = 2;
        lvl1_sword.required_level = 1;
        assert_eq!(requirement(&lvl1_sword), None);

        let mut pick = item(2901, 21, 1);
        pick.class = 2;
        pick.subclass = 14; // Miscellaneous tool
        pick.required_level = 10;
        assert_eq!(requirement(&pick), None);

        let mut shirt = item(38, 4, 1);
        shirt.class = 4;
        shirt.required_level = 10;
        assert_eq!(requirement(&shirt), None);

        let mut tabard = item(39, 19, 1);
        tabard.class = 4;
        tabard.required_level = 10;
        assert_eq!(requirement(&tabard), None);

        // Tooltip surfaces the skill requirement and avoids conflicting character-level text.
        let mut dagger = item(7166, 13, 1);
        dagger.class = 2;
        dagger.required_level = 6;
        let info = dagger.info();
        assert_eq!(info.required_level, 0);
        assert_eq!(info.description, "Requires Attack 6");
    }

    #[test]
    fn swap_refusal_leaves_both_slots_unchanged() {
        let mut d = defs();
        d[6].required_level = 6; // SWORD2 needs Attack 6
        let mut inv = Inventory::default();
        inv.place(MAIN_HAND, SWORD, 1).unwrap();
        inv.add(&d, SWORD2, 1).unwrap();
        let low = skills_at(Skill::Attack, 3);
        // Swapping equipped sword onto high-requirement pack weapon must refuse cleanly.
        assert_eq!(
            inv.swap(&d, MAIN_HAND, PACK_FIRST, &low).unwrap_err().code,
            err::LEVEL
        );
        assert_eq!(inv.get(MAIN_HAND).unwrap().entry, SWORD);
        assert_eq!(inv.get(PACK_FIRST).unwrap().entry, SWORD2);
    }

    #[test]
    fn rings_take_the_free_finger() {
        let d = defs();
        let skills = fresh_skills();
        let mut inv = Inventory::default();
        inv.add(&d, RING, 1).unwrap();
        inv.add(&d, RING, 1).unwrap();
        inv.auto_equip(&d, PACK_FIRST, &skills).unwrap();
        inv.auto_equip(&d, PACK_FIRST + 1, &skills).unwrap();
        assert!(inv.get(10).is_some() && inv.get(11).is_some());
    }

    #[test]
    fn two_hands_and_a_shield_do_not_mix() {
        let d = defs();
        let skills = fresh_skills();
        let mut inv = Inventory::default();
        inv.place(MAIN_HAND, SWORD, 1).unwrap();
        inv.place(OFF_HAND, SHIELD, 1).unwrap();
        inv.add(&d, GREATSWORD, 1).unwrap();
        // The greatsword in, the sword back to its slot, the shield to the pack.
        inv.auto_equip(&d, PACK_FIRST, &skills).unwrap();
        assert_eq!(inv.get(MAIN_HAND).unwrap().entry, GREATSWORD);
        assert!(inv.get(OFF_HAND).is_none());
        let shield = inv.items().find(|(_, s)| s.entry == SHIELD).unwrap().0;
        assert!(is_pack(shield));
        assert_eq!(
            inv.auto_equip(&d, shield, &skills).unwrap_err().code,
            err::TWO_HANDED_EQUIPPED
        );
    }

    #[test]
    fn stacks_merge_split_and_destroy() {
        let d = defs();
        let skills = fresh_skills();
        let mut inv = Inventory::default();
        inv.add(&d, JERKY, 10).unwrap();
        let c = inv.split(PACK_FIRST, PACK_FIRST + 3, 4).unwrap();
        assert_eq!(c.created[0].1.count, 4);
        assert_eq!(inv.get(PACK_FIRST).unwrap().count, 6);
        let c = inv.swap(&d, PACK_FIRST + 3, PACK_FIRST, &skills).unwrap();
        assert_eq!(inv.get(PACK_FIRST).unwrap().count, 10);
        assert_eq!(c.destroyed.len(), 1);
        inv.destroy(PACK_FIRST, 3).unwrap();
        assert_eq!(inv.get(PACK_FIRST).unwrap().count, 7);
        inv.destroy(PACK_FIRST, 0).unwrap();
        assert!(inv.get(PACK_FIRST).is_none());
        assert_eq!(
            inv.split(PACK_FIRST, PACK_FIRST + 1, 1).unwrap_err().code,
            err::SLOT_EMPTY
        );
    }

    #[test]
    fn armor_and_weapon_damage_come_from_what_is_worn() {
        let d = defs();
        let mut inv = Inventory::default();
        assert_eq!(inv.weapon_damage(&d), 0.0);
        inv.place(MAIN_HAND, SWORD, 1).unwrap();
        inv.place(8, BRACERS, 1).unwrap();
        inv.add(&d, SHIELD, 1).unwrap();
        assert_eq!(inv.armor(&d), 20);
        assert_eq!(inv.weapon_damage(&d), 3.0);
    }

    #[test]
    fn guids_are_items_and_never_repeat() {
        let d = defs();
        let mut inv = Inventory::default();
        let a = inv.place(0, BRACERS, 1).unwrap().guid;
        let b = inv.add(&d, BRACERS, 1).unwrap().created[0].1.guid;
        assert_ne!(a, b);
        assert!(benilla_protocol::guid::is_item(a));
        assert_eq!(inv.slot_of(b), Some(PACK_FIRST));
        assert!(inv.holds(BRACERS));
    }

    #[test]
    fn count_of_sums_pack_stacks_and_ignores_equipped_slots() {
        let mut inv = Inventory::default();
        assert_eq!(inv.count_of(JERKY), 0);
        // Worn item does not count toward pack count_of.
        inv.place(MAIN_HAND, SWORD, 1).unwrap();
        assert_eq!(inv.count_of(SWORD), 0);
        // Single stack in pack.
        inv.place(PACK_FIRST, JERKY, 7).unwrap();
        assert_eq!(inv.count_of(JERKY), 7);
        // Multiple stacks across pack slots.
        inv.place(PACK_FIRST + 2, JERKY, 15).unwrap();
        inv.place(PACK_FIRST + 5, BRACERS, 1).unwrap();
        assert_eq!(inv.count_of(JERKY), 22);
        // Equipped + pack of the same entry: only pack is counted.
        inv.place(PACK_FIRST + 1, SWORD, 1).unwrap();
        assert_eq!(inv.count_of(SWORD), 1);
    }

    #[test]
    fn has_item_checks_both_worn_and_pack_slots() {
        let mut inv = Inventory::default();
        assert!(!inv.has_item(SWORD));
        assert!(!inv.has_item(JERKY));
        inv.place(MAIN_HAND, SWORD, 1).unwrap();
        assert!(inv.has_item(SWORD));
        inv.place(PACK_FIRST, JERKY, 3).unwrap();
        assert!(inv.has_item(JERKY));
    }

    #[test]
    fn remove_entry_and_change_are_atomic_across_pack_stacks() {
        let mut inv = Inventory::default();
        let g1 = inv.place(PACK_FIRST, JERKY, 5).unwrap().guid;
        let g2 = inv.place(PACK_FIRST + 2, JERKY, 8).unwrap().guid;
        inv.place(MAIN_HAND, SWORD, 1).unwrap();

        // Removing 0 is a no-op returning an empty Change.
        let zero = inv.remove_entry_change(JERKY, 0).unwrap();
        assert_eq!(zero, Change::default());
        assert_eq!(inv.count_of(JERKY), 13);

        // Short count fails without mutating anything.
        let before: Vec<(u8, Stack)> = inv.items().collect();
        assert!(inv.remove_entry_change(JERKY, 14).is_none());
        assert!(!inv.remove_entry(JERKY, 14));
        assert!(!inv.remove_entry(SWORD, 1), "worn items are never removed");
        assert_eq!(inv.items().collect::<Vec<_>>(), before);

        // Partial removal from the first stack.
        let partial = inv.remove_entry_change(JERKY, 2).unwrap();
        assert!(partial.destroyed.is_empty());
        assert_eq!(partial.recounted.len(), 1);
        assert_eq!(
            (partial.recounted[0].guid, partial.recounted[0].count),
            (g1, 3)
        );
        assert_eq!(inv.get(PACK_FIRST).unwrap().count, 3);
        assert_eq!(inv.get(PACK_FIRST + 2).unwrap().count, 8);

        // Removal spanning multiple stacks: destroys first stack, recounts second.
        let span = inv.remove_entry_change(JERKY, 6).unwrap();
        assert_eq!(span.destroyed, vec![g1]);
        assert_eq!(span.recounted.len(), 1);
        assert_eq!((span.recounted[0].guid, span.recounted[0].count), (g2, 5));
        assert!(inv.get(PACK_FIRST).is_none());
        assert_eq!(inv.get(PACK_FIRST + 2).unwrap().count, 5);

        // Exact removal of the remaining stack destroys it cleanly.
        assert!(inv.remove_entry(JERKY, 5));
        assert_eq!(inv.count_of(JERKY), 0);
        assert!(inv.get(PACK_FIRST + 2).is_none());
        assert!(inv.has_item(SWORD), "worn sword untouched");
    }
}
