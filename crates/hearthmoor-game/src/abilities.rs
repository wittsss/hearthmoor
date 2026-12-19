//! The abilities and the kits that own their resources, as data (`content/abilities.toml`, built
//! into the binary). An ability unlocks at a skill level, sets up or pays off an effect
//! ([`super::effects`]), and costs its kit's resource. Nothing here knows a class: a new kit and
//! its abilities are new rows, and [`HERO_KIT`] is the one place the hero's is named.

use std::sync::LazyLock;

use bevy::prelude::*;
use serde::Deserialize;

use super::effects::{Effect, Effects};
use super::skills::Skill;

const DATA: &str = include_str!("content/abilities.toml");

/// The kit the hero plays.
pub(super) const HERO_KIT: &str = "warrior";

/// The hero's kit; an empty one when the data is unreadable, which [`book`] has logged.
pub(super) fn hero_kit() -> &'static Kit {
    static NONE: Kit = Kit {
        id: String::new(),
        name: String::new(),
        resource: ResourceKind::Rage,
        max: 1.0,
        gain_dealt: 0.0,
        gain_taken: 0.0,
        decay: 0.0,
        regen: 0.0,
    };
    book().kit(HERO_KIT).unwrap_or(&NONE)
}

/// What a kit spends: rage builds from blows given and taken and fades out of combat; energy
/// comes back on its own.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum ResourceKind {
    Rage,
    Energy,
}

impl ResourceKind {
    pub(super) fn name(self) -> &'static str {
        match self {
            ResourceKind::Rage => "rage",
            ResourceKind::Energy => "energy",
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Kit {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) resource: ResourceKind,
    pub(super) max: f32,
    /// Resource gained per point of damage the hero deals, and per point it takes.
    #[serde(default)]
    pub(super) gain_dealt: f32,
    #[serde(default)]
    pub(super) gain_taken: f32,
    /// Resource lost per second out of combat, and regained per second.
    #[serde(default)]
    pub(super) decay: f32,
    #[serde(default)]
    pub(super) regen: f32,
}

impl Kit {
    pub(super) fn after_dealt(&self, pool: f32, damage: f32) -> f32 {
        (pool + damage * self.gain_dealt).min(self.max)
    }

    pub(super) fn after_taken(&self, pool: f32, damage: f32) -> f32 {
        (pool + damage * self.gain_taken).min(self.max)
    }

    /// The pool `dt` seconds on: it regenerates, and decays when the hero is out of combat.
    pub(super) fn after_time(&self, pool: f32, dt: f32, calm: bool) -> f32 {
        let decay = if calm { self.decay } else { 0.0 };
        (pool + (self.regen - decay) * dt).clamp(0.0, self.max)
    }
}

/// A number that grows with the swing and a skill: `swing × the hero's swing + flat + per_level ×
/// the skill's level`.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(super) struct Scale {
    #[serde(default)]
    swing: f32,
    #[serde(default)]
    flat: f32,
    #[serde(default)]
    per_level: f32,
    level_skill: Skill,
}

impl Scale {
    pub(super) fn amount(&self, swing: f32, level: impl Fn(Skill) -> u32) -> f32 {
        self.swing * swing + self.flat + self.per_level * level(self.level_skill) as f32
    }
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Unlock {
    pub(super) skill: Skill,
    pub(super) level: u32,
}

/// An effect the ability sets on what it hits; a bleed carries the damage it deals.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Applies {
    pub(super) effect: Effect,
    #[serde(default)]
    power: Option<Scale>,
}

/// A hit on a target that has `effect` lands `mult` times as hard.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct BonusVs {
    pub(super) effect: Effect,
    pub(super) mult: f32,
}

/// A hit on a target that has `effect` adds `secs` to it.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Extends {
    pub(super) effect: Effect,
    pub(super) secs: f32,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct AbilityDef {
    pub(super) key: String,
    pub(super) name: String,
    pub(super) kit: String,
    /// The `Spell.dbc` id whose visuals it plays.
    pub(super) spell: u32,
    /// The action-bar slot, 1 to 4, which is also its key.
    pub(super) slot: u8,
    pub(super) unlock: Unlock,
    pub(super) cooldown: f32,
    /// In the kit's resource.
    #[serde(default)]
    pub(super) cost: f32,
    /// The blow it lands; none for one that only sets an effect.
    #[serde(default)]
    pub(super) hit: Option<Scale>,
    /// Hits everything within this many yards of the hero, not just the target.
    #[serde(default)]
    pub(super) radius: Option<f32>,
    #[serde(default)]
    pub(super) applies: Vec<Applies>,
    #[serde(default)]
    pub(super) bonus_vs: Vec<BonusVs>,
    #[serde(default)]
    pub(super) extends: Vec<Extends>,
    /// Usable only while the hero has this effect.
    #[serde(default)]
    pub(super) requires_effect: Option<Effect>,
}

/// What a landed ability did to one target's effects.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Landed {
    pub(super) extended: Vec<Effect>,
    pub(super) applied: Vec<Effect>,
}

impl AbilityDef {
    /// Whether `level` of the unlock skill is enough.
    pub(super) fn unlocked_at(&self, level: u32) -> bool {
        level >= self.unlock.level
    }

    /// The effect the hero lacks, if one is required and missing.
    pub(super) fn missing(&self, hero: &Effects) -> Option<Effect> {
        self.requires_effect.filter(|e| !hero.has(*e))
    }

    /// Who it hits among `foes` (id and the gap from the hero to its edge): everything within
    /// `radius`, or the selected foe when in `reach`.
    pub(super) fn pick<K: Copy + PartialEq>(
        &self,
        foes: &[(K, f32)],
        selected: Option<K>,
        reach: f32,
    ) -> Vec<K> {
        match self.radius {
            Some(r) => foes
                .iter()
                .filter(|(_, gap)| *gap <= r)
                .map(|(k, _)| *k)
                .collect(),
            None => foes
                .iter()
                .filter(|(k, gap)| Some(*k) == selected && *gap <= reach)
                .map(|(k, _)| *k)
                .collect(),
        }
    }

    /// How much harder it hits a target with these effects.
    pub(super) fn damage_mult(&self, target: &Effects) -> f32 {
        self.bonus_vs
            .iter()
            .filter(|b| target.has(b.effect))
            .map(|b| b.mult)
            .product()
    }

    /// The blow's damage before the roll and any bonus.
    pub(super) fn hit_damage(&self, swing: f32, level: impl Fn(Skill) -> u32) -> Option<f32> {
        self.hit.map(|s| s.amount(swing, level))
    }

    /// Extends and applies its effects on `target`; what it did. The damage bonus reads the
    /// target before this, so an effect an ability sets does not buff its own hit.
    pub(super) fn land(
        &self,
        target: &mut Effects,
        swing: f32,
        level: impl Fn(Skill) -> u32,
    ) -> Landed {
        let mut landed = Landed::default();
        for x in &self.extends {
            if target.extend(x.effect, x.secs) {
                landed.extended.push(x.effect);
            }
        }
        for a in &self.applies {
            let power = a.power.map_or(0.0, |s| s.amount(swing, &level));
            target.apply(a.effect, power);
            landed.applied.push(a.effect);
        }
        landed
    }

    /// Whether what it pays off is there: the effect it needs on the hero, or one it hits harder
    /// or longer on the target.
    pub(super) fn payoff(&self, hero: &Effects, target: Option<&Effects>) -> bool {
        self.requires_effect.is_some_and(|e| hero.has(e))
            || target.is_some_and(|t| {
                self.bonus_vs.iter().any(|b| t.has(b.effect))
                    || self.extends.iter().any(|x| t.has(x.effect))
            })
    }

    /// What stops the ability being used yet, for the chronicle.
    pub(super) fn needs(&self) -> String {
        format!("{} {}", self.unlock.skill.name(), self.unlock.level)
    }
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    #[serde(default)]
    kit: Vec<Kit>,
    #[serde(default)]
    ability: Vec<AbilityDef>,
}

impl Book {
    pub(super) fn kit(&self, id: &str) -> Option<&Kit> {
        self.kit.iter().find(|k| k.id == id)
    }

    pub(super) fn ability(&self, key: &str) -> Option<&AbilityDef> {
        self.ability.iter().find(|a| a.key == key)
    }

    /// A kit's abilities in bar order.
    pub(super) fn abilities_of(&self, kit: &str) -> Vec<&AbilityDef> {
        let mut out: Vec<_> = self.ability.iter().filter(|a| a.kit == kit).collect();
        out.sort_by_key(|a| a.slot);
        out
    }

    /// Everything wrong with the data that parsing alone does not catch.
    pub(super) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, k) in self.kit.iter().enumerate() {
            if self.kit[..i].iter().any(|o| o.id == k.id) {
                out.push(format!("kit {}: id used twice", k.id));
            }
            if k.max <= 0.0 {
                out.push(format!("kit {}: no room for its resource", k.id));
            }
        }
        for (i, a) in self.ability.iter().enumerate() {
            if self.ability[..i].iter().any(|o| o.key == a.key) {
                out.push(format!("{}: key used twice", a.key));
            }
            if self.kit(&a.kit).is_none() {
                out.push(format!("{}: no kit `{}`", a.key, a.kit));
            }
            if !(1..=4).contains(&a.slot) {
                out.push(format!(
                    "{}: slot {} is not on the bar (1-4)",
                    a.key, a.slot
                ));
            }
            if self.ability[..i]
                .iter()
                .any(|o| o.kit == a.kit && o.slot == a.slot)
            {
                out.push(format!("{}: slot {} taken", a.key, a.slot));
            }
            if a.cooldown <= 0.0 || a.cost < 0.0 || a.unlock.level == 0 {
                out.push(format!("{}: cooldown, cost or unlock level is off", a.key));
            }
            if a.hit.is_none() && a.applies.is_empty() {
                out.push(format!("{}: does nothing", a.key));
            }
            if a.bonus_vs.iter().any(|b| b.mult <= 0.0) {
                out.push(format!("{}: a bonus of nothing", a.key));
            }
            if a.applies
                .iter()
                .any(|x| x.effect == Effect::Bleeding && x.power.is_none())
            {
                out.push(format!("{}: a bleed with no damage", a.key));
            }
        }
        out
    }
}

/// The abilities and kits, parsed once.
pub(super) fn book() -> &'static Book {
    static BOOK: LazyLock<Book> = LazyLock::new(|| match toml::from_str::<Book>(DATA) {
        Ok(book) => {
            for problem in book.problems() {
                error!("hearthmoor: ability data: {problem}");
            }
            book
        }
        Err(e) => {
            error!("hearthmoor: ability data unreadable: {e}");
            Book::default()
        }
    });
    &BOOK
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Effect::{Bleeding, Dazed, Opening};

    fn def(key: &str) -> &'static AbilityDef {
        book().ability(key).unwrap_or_else(|| panic!("no {key}"))
    }

    /// Skill levels for the damage numbers: Attack 10, Strength 10, Defence 10.
    fn tens(_: Skill) -> u32 {
        10
    }

    #[test]
    fn the_data_is_sound() {
        let b: Book = toml::from_str(DATA).expect("abilities.toml parses");
        assert_eq!(b.problems(), Vec::<String>::new());
        assert!(b.kit(HERO_KIT).is_some());
        let bar: Vec<_> = b
            .abilities_of(HERO_KIT)
            .iter()
            .map(|a| a.key.as_str())
            .collect();
        assert_eq!(bar, ["heroic_strike", "thunder_clap", "rend", "revenge"]);
    }

    #[test]
    fn each_ability_unlocks_at_its_skill_level() {
        for (key, skill, level) in [
            ("heroic_strike", Skill::Attack, 1),
            ("thunder_clap", Skill::Strength, 5),
            ("rend", Skill::Attack, 10),
            ("revenge", Skill::Defence, 10),
        ] {
            let a = def(key);
            assert_eq!((a.unlock.skill, a.unlock.level), (skill, level), "{key}");
            assert!(!a.unlocked_at(level - 1), "{key} unlocks no sooner");
            assert!(a.unlocked_at(level));
        }
    }

    #[test]
    fn heroic_strike_hits_a_dazed_target_half_again_as_hard() {
        let hs = def("heroic_strike");
        let mut target = Effects::default();
        assert_eq!(hs.damage_mult(&target), 1.0);
        target.apply(Dazed, 0.0);
        assert_eq!(hs.damage_mult(&target), 1.5);
        // A bleed alone is no bonus to the hit.
        let mut bleeding = Effects::default();
        bleeding.apply(Bleeding, 30.0);
        assert_eq!(hs.damage_mult(&bleeding), 1.0);
    }

    #[test]
    fn heroic_strike_adds_three_seconds_to_a_bleed() {
        let hs = def("heroic_strike");
        let mut target = Effects::default();
        assert_eq!(hs.land(&mut target, 10.0, tens), Landed::default());
        target.apply(Bleeding, 30.0);
        let before = target.left(Bleeding);
        let landed = hs.land(&mut target, 10.0, tens);
        assert_eq!(landed.extended, [Bleeding]);
        assert!((target.left(Bleeding) - before - 3.0).abs() < 1e-4);
    }

    #[test]
    fn rend_sets_a_bleed_that_carries_its_damage() {
        let rend = def("rend");
        assert!(rend.hit.is_none());
        let mut target = Effects::default();
        let landed = rend.land(&mut target, 28.0, tens);
        assert_eq!(landed.applied, [Bleeding]);
        let total: f32 =
            std::iter::from_fn(|| target.has(Bleeding).then(|| target.tick(0.05))).sum();
        // 1.2 swings and 3 a level of Attack: 1.2 × 28 + 3 × 10 over twelve seconds.
        assert!((total - 63.6).abs() < 0.1, "{total}");
    }

    #[test]
    fn revenge_wants_an_opening() {
        let revenge = def("revenge");
        let mut hero = Effects::default();
        assert_eq!(revenge.missing(&hero), Some(Opening), "refused without one");
        hero.apply(Opening, 0.0);
        assert_eq!(revenge.missing(&hero), None, "allowed with one");
        hero.tick(crate::effects::OPENING_S + 0.1);
        assert_eq!(
            revenge.missing(&hero),
            Some(Opening),
            "refused once it closes"
        );
        // The others ask for nothing.
        for key in ["heroic_strike", "thunder_clap", "rend"] {
            assert_eq!(def(key).missing(&Effects::default()), None, "{key}");
        }
    }

    #[test]
    fn revenge_dazes_what_it_hits() {
        let mut target = Effects::default();
        let landed = def("revenge").land(&mut target, 28.0, tens);
        assert_eq!(landed.applied, [Dazed]);
        assert!(target.has(Dazed));
    }

    #[test]
    fn thunder_clap_dazes_everything_in_range() {
        let clap = def("thunder_clap");
        // Gaps from the hero's edge to each foe's: 3 of the 4 are inside the 8 yards.
        let foes = [(1u32, 0.5), (2, 7.9), (3, 8.0), (4, 8.1)];
        let hit = clap.pick(&foes, Some(4), 2.6);
        assert_eq!(hit, [1, 2, 3], "the target is no different from the rest");
        let mut afflicted: Vec<(u32, Effects)> =
            foes.iter().map(|(k, _)| (*k, Effects::default())).collect();
        for (k, fx) in &mut afflicted {
            if hit.contains(k) {
                clap.land(fx, 20.0, tens);
            }
        }
        let dazed: Vec<u32> = afflicted
            .iter()
            .filter(|(_, fx)| fx.has(Dazed))
            .map(|(k, _)| *k)
            .collect();
        assert_eq!(dazed, [1, 2, 3]);
    }

    #[test]
    fn single_target_abilities_need_the_target_in_reach() {
        let hs = def("heroic_strike");
        let foes = [(1u32, 1.0), (2, 5.0)];
        assert_eq!(hs.pick(&foes, Some(1), 2.6), [1]);
        assert!(hs.pick(&foes, Some(2), 2.6).is_empty(), "out of reach");
        assert!(hs.pick(&foes, None, 2.6).is_empty(), "nothing selected");
    }

    #[test]
    fn a_button_glows_for_its_payoff() {
        let (hs, revenge) = (def("heroic_strike"), def("revenge"));
        let (mut hero, mut target) = (Effects::default(), Effects::default());
        assert!(!hs.payoff(&hero, Some(&target)));
        assert!(!revenge.payoff(&hero, Some(&target)));
        target.apply(Dazed, 0.0);
        assert!(hs.payoff(&hero, Some(&target)), "a dazed target");
        assert!(!hs.payoff(&hero, None), "no target");
        let mut bleeding = Effects::default();
        bleeding.apply(Bleeding, 10.0);
        assert!(hs.payoff(&hero, Some(&bleeding)), "a bleeding target");
        hero.apply(Opening, 0.0);
        assert!(revenge.payoff(&hero, None), "an opening is up");
        assert!(
            !def("rend").payoff(&hero, Some(&target)),
            "Rend has no payoff"
        );
    }

    #[test]
    fn the_old_damage_numbers_are_the_baseline() {
        // Heroic Strike was 1.4 swings and 4 a level; Thunder Clap 5 and 2.5 a level.
        let hs = def("heroic_strike").hit_damage(10.0, tens).unwrap();
        assert!((hs - (14.0 + 40.0)).abs() < 1e-4, "{hs}");
        let tc = def("thunder_clap").hit_damage(10.0, tens).unwrap();
        assert!((tc - (5.0 + 25.0)).abs() < 1e-4, "{tc}");
    }

    #[test]
    fn a_kit_gains_and_spends_its_own_resource() {
        let b = book();
        let kit = b.kit(HERO_KIT).unwrap();
        assert_eq!(kit.resource, ResourceKind::Rage);
        let a = kit.after_dealt(0.0, 10.0);
        assert!(a > 0.0 && a <= kit.max);
        assert!(kit.after_taken(a, 10.0) > a);
        assert_eq!(kit.after_dealt(kit.max, 50.0), kit.max, "capped");
        assert!(kit.after_time(a, 1.0, true) < a, "fades out of combat");
        assert_eq!(kit.after_time(a, 1.0, false), a, "holds in combat");
    }
}
