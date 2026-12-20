//! Effects: timed conditions on a unit that abilities and consumables set up and pay off.
//! Dazed, Bleeding and Sundered sit on creatures ([`Afflictions`]); Opening and elixir buffs
//! (Might, Fortified) sit on the hero (`HeroState::effects`).

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

/// Dazed: movement slowed by half, seconds.
pub(super) const DAZE_S: f32 = 6.0;
pub(super) const DAZE_SPEED: f32 = 0.5;
/// Bleeding: damage over this long, in ticks this far apart.
pub(super) const BLEED_S: f32 = 12.0;
pub(super) const BLEED_TICK_S: f32 = 2.0;
/// Sundered: armour lost per stack, stacks, and how long a stack lasts.
pub(super) const SUNDER_S: f32 = 30.0;
pub(super) const SUNDER_MAX: u8 = 5;
pub(super) const SUNDER_ARMOR_PER_STACK: f32 = 0.1;
/// Opening: the window after a dodge or a block.
pub(super) const OPENING_S: f32 = 4.0;
/// Fallback duration for elixir buffs when applied without an explicit duration.
const BUFF_DEFAULT_S: f32 = 300.0;

const EPS: f32 = 1e-3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Effect {
    /// Movement slowed 50%.
    Dazed,
    /// Damage over time.
    Bleeding,
    /// Armour lowered, stacking.
    Sundered,
    /// A dodge or a block just happened: the window an answering ability needs.
    Opening,
    /// Battle elixir: increases melee and ability damage dealt.
    Might,
    /// Guardian elixir: reduces damage taken.
    Fortified,
}

impl Effect {
    pub(super) fn name(self) -> &'static str {
        match self {
            Effect::Dazed => "Dazed",
            Effect::Bleeding => "Bleeding",
            Effect::Sundered => "Sundered",
            Effect::Opening => "Opening",
            Effect::Might => "Might",
            Effect::Fortified => "Fortified",
        }
    }

    fn duration(self) -> f32 {
        match self {
            Effect::Dazed => DAZE_S,
            Effect::Bleeding => BLEED_S,
            Effect::Sundered => SUNDER_S,
            Effect::Opening => OPENING_S,
            Effect::Might | Effect::Fortified => BUFF_DEFAULT_S,
        }
    }

    fn max_stacks(self) -> u8 {
        match self {
            Effect::Sundered => SUNDER_MAX,
            _ => 1,
        }
    }
}

#[derive(Clone, Debug)]
struct Active {
    effect: Effect,
    left: f32,
    stacks: u8,
    /// Bleeding: the damage a full [`BLEED_S`] deals.
    /// Might / Fortified: the fractional damage modifier (e.g. `0.10` for ±10%).
    power: f32,
    /// Bleeding: seconds to the next tick.
    tick_t: f32,
    /// Optional exclusivity group (e.g. `"battle_elixir"`, `"guardian_elixir"`): applying a new
    /// buff in the same group replaces any earlier buff in that group.
    group: Option<String>,
}

/// What is on one unit.
#[derive(Clone, Debug, Default)]
pub(super) struct Effects {
    active: Vec<Active>,
}

impl Effects {
    fn find(&self, e: Effect) -> Option<&Active> {
        self.active.iter().find(|a| a.effect == e)
    }

    pub(super) fn has(&self, e: Effect) -> bool {
        self.find(e).is_some()
    }

    pub(super) fn stacks(&self, e: Effect) -> u8 {
        self.find(e).map_or(0, |a| a.stacks)
    }

    /// Seconds left on `e`, 0 when it is not there.
    pub(super) fn left(&self, e: Effect) -> f32 {
        self.find(e).map_or(0.0, |a| a.left)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    /// Sets `e` on the unit. A new application refreshes the time, never cutting short what an
    /// extension added; a stacking effect gains a stack up to its cap; `power` is a bleed's total
    /// damage over [`BLEED_S`].
    pub(super) fn apply(&mut self, e: Effect, power: f32) {
        if let Some(a) = self.active.iter_mut().find(|a| a.effect == e) {
            a.left = a.left.max(e.duration());
            a.stacks = (a.stacks + 1).min(e.max_stacks());
            if e == Effect::Bleeding {
                a.power = power;
            }
            return;
        }
        self.active.push(Active {
            effect: e,
            left: e.duration(),
            stacks: 1,
            power,
            tick_t: BLEED_TICK_S,
            group: None,
        });
    }

    /// Sets a timed buff in `group` (`"battle_elixir"`, `"guardian_elixir"`, ...). Any existing
    /// buff in the same `group` (or of the same [`Effect`]) is replaced.
    pub(super) fn apply_buff(&mut self, e: Effect, group: &str, duration_secs: f32, amount: f32) {
        self.active
            .retain(|a| a.effect != e && a.group.as_deref() != Some(group));
        if duration_secs <= EPS {
            return;
        }
        self.active.push(Active {
            effect: e,
            left: duration_secs,
            stacks: 1,
            power: amount,
            tick_t: 0.0,
            group: Some(group.to_string()),
        });
    }

    /// Active grouped buffs (such as elixirs) with their remaining seconds, in application order.
    pub(super) fn buffs(&self) -> impl Iterator<Item = (Effect, f32)> + '_ {
        self.active
            .iter()
            .filter(|a| a.group.is_some())
            .map(|a| (a.effect, a.left))
    }

    /// Adds `secs` to `e` when it is on the unit; whether it was.
    pub(super) fn extend(&mut self, e: Effect, secs: f32) -> bool {
        match self.active.iter_mut().find(|a| a.effect == e) {
            Some(a) => {
                a.left += secs;
                true
            }
            None => false,
        }
    }

    /// Removes `e` from the unit; how many stacks were cleared (0 when absent).
    pub(super) fn remove(&mut self, e: Effect) -> u8 {
        match self.active.iter().position(|a| a.effect == e) {
            Some(i) => self.active.swap_remove(i).stacks,
            None => 0,
        }
    }

    pub(super) fn clear(&mut self) {
        self.active.clear();
    }

    /// Advances every effect by `dt`; the bleed damage that came due.
    pub(super) fn tick(&mut self, dt: f32) -> f32 {
        let mut due = 0.0;
        for a in &mut self.active {
            if a.effect == Effect::Bleeding {
                a.tick_t -= dt.min(a.left);
                while a.tick_t <= EPS {
                    due += a.power * BLEED_TICK_S / BLEED_S;
                    a.tick_t += BLEED_TICK_S;
                }
            }
            a.left -= dt;
        }
        self.active.retain(|a| a.left > EPS);
        due
    }

    /// The share of its speed a unit keeps.
    pub(super) fn speed(&self) -> f32 {
        if self.has(Effect::Dazed) {
            DAZE_SPEED
        } else {
            1.0
        }
    }

    /// The share of its armour a unit keeps.
    #[allow(dead_code)] // Sundered is defined ahead of the ability that sets it
    pub(super) fn armor(&self) -> f32 {
        1.0 - SUNDER_ARMOR_PER_STACK * f32::from(self.stacks(Effect::Sundered))
    }

    /// Multiplier on melee and ability damage dealt (`1.0` without Might; `1.10` with +10% Might).
    pub(super) fn damage_dealt_mult(&self) -> f32 {
        self.find(Effect::Might).map_or(1.0, |a| 1.0 + a.power)
    }

    /// Multiplier on damage taken (`1.0` without Fortified; `0.90` with -10% Fortified).
    pub(super) fn damage_taken_mult(&self) -> f32 {
        self.find(Effect::Fortified)
            .map_or(1.0, |a| (1.0 - a.power).max(0.0))
    }
}

/// The effects on each creature.
#[derive(Resource, Default)]
pub(super) struct Afflictions {
    by_unit: HashMap<Entity, Effects>,
}

impl Afflictions {
    pub(super) fn get(&self, e: Entity) -> Option<&Effects> {
        self.by_unit.get(&e)
    }

    /// The effects on `e`, to change them; none made for a unit that has none.
    pub(super) fn get_mut(&mut self, e: Entity) -> Option<&mut Effects> {
        self.by_unit.get_mut(&e)
    }

    /// The share of its speed `e` keeps: what a creature's movement multiplies its pace by.
    pub(super) fn speed(&self, e: Entity) -> f32 {
        self.get(e).map_or(1.0, Effects::speed)
    }

    pub(super) fn on(&mut self, e: Entity) -> &mut Effects {
        self.by_unit.entry(e).or_default()
    }

    /// Forgets the units `keep` says are gone.
    pub(super) fn retain(&mut self, keep: impl Fn(Entity) -> bool) {
        self.by_unit.retain(|e, _| keep(*e));
    }

    /// Advances every unit's effects; the bleed damage each took, and forgets the cleared.
    pub(super) fn tick(&mut self, dt: f32) -> Vec<(Entity, f32)> {
        let mut due = Vec::new();
        for (e, fx) in &mut self.by_unit {
            let d = fx.tick(dt);
            if d > 0.0 {
                due.push((*e, d));
            }
        }
        self.by_unit.retain(|_, fx| !fx.is_empty());
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_expire_on_their_own_clock() {
        let mut fx = Effects::default();
        fx.apply(Effect::Dazed, 0.0);
        assert!(fx.has(Effect::Dazed));
        assert_eq!(fx.speed(), 0.5);
        fx.tick(DAZE_S - 0.1);
        assert!(fx.has(Effect::Dazed));
        fx.tick(0.2);
        assert!(!fx.has(Effect::Dazed));
        assert_eq!(fx.speed(), 1.0);
    }

    #[test]
    fn a_bleed_deals_its_power_over_twelve_seconds() {
        let mut fx = Effects::default();
        fx.apply(Effect::Bleeding, 60.0);
        let mut total = 0.0;
        let mut t = 0.0;
        while fx.has(Effect::Bleeding) {
            total += fx.tick(0.05);
            t += 0.05;
            assert!(t < 20.0, "it ends");
        }
        assert!((total - 60.0).abs() < 0.01, "{total}");
        assert!((t - BLEED_S).abs() < 0.1, "{t}");
    }

    #[test]
    fn extending_a_bleed_adds_time_and_ticks() {
        let mut fx = Effects::default();
        assert!(!fx.extend(Effect::Bleeding, 3.0), "nothing to extend");
        fx.apply(Effect::Bleeding, 60.0);
        fx.tick(1.0);
        assert!(fx.extend(Effect::Bleeding, 3.0));
        assert!((fx.left(Effect::Bleeding) - (BLEED_S - 1.0 + 3.0)).abs() < 1e-4);
        let mut total = 0.0;
        while fx.has(Effect::Bleeding) {
            total += fx.tick(0.05);
        }
        // 14 s are left and a tick is due in 1: ticks at 1, 3, ... 13 s, 10 each.
        assert!((total - 70.0).abs() < 0.01, "{total}");
    }

    #[test]
    fn reapplying_keeps_the_longer_time() {
        let mut fx = Effects::default();
        fx.apply(Effect::Bleeding, 60.0);
        fx.tick(2.0);
        assert!(fx.extend(Effect::Bleeding, 3.0));
        // 13 s left of a 15 s bleed: a new Rend must not cut it back to 12.
        fx.apply(Effect::Bleeding, 60.0);
        assert!((fx.left(Effect::Bleeding) - (BLEED_S - 2.0 + 3.0)).abs() < 1e-4);
        // Past the extension's end, a fresh application still refreshes to the full time.
        fx.tick(10.0);
        fx.apply(Effect::Bleeding, 60.0);
        assert!((fx.left(Effect::Bleeding) - BLEED_S).abs() < 1e-4);
    }

    #[test]
    fn sundered_stacks_to_five_and_refreshes() {
        let mut fx = Effects::default();
        for n in 1..=7u8 {
            fx.apply(Effect::Sundered, 0.0);
            assert_eq!(fx.stacks(Effect::Sundered), n.min(SUNDER_MAX));
        }
        assert!((fx.armor() - 0.5).abs() < 1e-6);
        fx.tick(SUNDER_S - 1.0);
        fx.apply(Effect::Sundered, 0.0);
        fx.tick(5.0);
        assert!(fx.has(Effect::Sundered), "a new stack refreshed the time");
    }

    #[test]
    fn removing_an_effect_clears_all_stacks_and_leaves_the_rest() {
        let mut fx = Effects::default();
        assert_eq!(fx.remove(Effect::Sundered), 0);
        for _ in 0..3 {
            fx.apply(Effect::Sundered, 0.0);
        }
        fx.apply(Effect::Bleeding, 40.0);
        assert_eq!(fx.remove(Effect::Sundered), 3);
        assert!(!fx.has(Effect::Sundered));
        assert_eq!(fx.stacks(Effect::Sundered), 0);
        assert!(fx.has(Effect::Bleeding), "other effects stay intact");
    }

    #[test]
    fn afflictions_forget_what_ran_out() {
        let mut a = Afflictions::default();
        let e = World::new().spawn_empty().id();
        a.on(e).apply(Effect::Dazed, 0.0);
        assert!(a.get(e).is_some_and(|fx| fx.has(Effect::Dazed)));
        a.tick(DAZE_S + 1.0);
        assert!(a.get(e).is_none());
    }

    #[test]
    fn a_creatures_pace_follows_its_effects() {
        let mut a = Afflictions::default();
        let (dazed, free) = {
            let mut w = World::new();
            (w.spawn_empty().id(), w.spawn_empty().id())
        };
        a.on(dazed).apply(Effect::Dazed, 0.0);
        a.on(free).apply(Effect::Bleeding, 10.0);
        assert_eq!(a.speed(dazed), DAZE_SPEED);
        assert_eq!(a.speed(free), 1.0);
        a.tick(DAZE_S + 1.0);
        assert_eq!(a.speed(dazed), 1.0);
    }

    #[test]
    fn buffs_replace_within_group_and_modify_damage_by_exact_amount() {
        let mut fx = Effects::default();
        assert_eq!(fx.damage_dealt_mult(), 1.0);
        assert_eq!(fx.damage_taken_mult(), 1.0);

        fx.apply_buff(Effect::Might, "battle_elixir", 300.0, 0.10);
        fx.apply_buff(Effect::Fortified, "guardian_elixir", 300.0, 0.10);
        assert!((fx.damage_dealt_mult() - 1.10).abs() < 1e-6);
        assert!((fx.damage_taken_mult() - 0.90).abs() < 1e-6);
        assert_eq!(fx.buffs().count(), 2);

        // A new buff in the same group replaces the old one, leaving other groups intact.
        fx.tick(100.0);
        assert!((fx.left(Effect::Might) - 200.0).abs() < 1e-4);
        fx.apply_buff(Effect::Might, "battle_elixir", 300.0, 0.15);
        assert!((fx.left(Effect::Might) - 300.0).abs() < 1e-4);
        assert!((fx.damage_dealt_mult() - 1.15).abs() < 1e-6);
        assert!((fx.left(Effect::Fortified) - 200.0).abs() < 1e-4);
        assert_eq!(fx.buffs().count(), 2);

        // Even a different Effect variant in the same group replaces the earlier group member.
        fx.apply_buff(Effect::Fortified, "battle_elixir", 120.0, 0.20);
        assert!(!fx.has(Effect::Might));
        assert_eq!(fx.buffs().count(), 1);
        assert!((fx.left(Effect::Fortified) - 120.0).abs() < 1e-4);
        assert!((fx.damage_taken_mult() - 0.80).abs() < 1e-6);

        // Buffs expire when their duration elapses.
        fx.tick(121.0);
        assert!(fx.is_empty());
        assert_eq!(fx.damage_dealt_mult(), 1.0);
        assert_eq!(fx.damage_taken_mult(), 1.0);
    }
}
