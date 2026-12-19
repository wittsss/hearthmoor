//! Quests: the content (`content/<zone>.toml`, Hearthmoor's own writing, built into the binary),
//! what the hero has taken and how far along it is, and the rewards. Progress comes from the
//! fight's [`Killed`] and [`AbilityLanded`] messages and from the skill levels.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::Deserialize;

use super::abilities;
use super::craft;
use super::rng::Rng;
use super::save::{QuestSave, SaveFile};
use super::skills::{Skill, Skills};

const NORTHSHIRE: &str = include_str!("content/northshire.toml");

/// A creature died to the hero.
#[derive(Message, Clone, Copy, Debug)]
pub(super) struct Killed {
    pub(super) entry: u32,
}

/// An ability landed on `targets` foes at once.
#[derive(Message, Clone, Debug)]
pub(super) struct AbilityLanded {
    /// The ability's key in `abilities.toml`.
    pub(super) ability: String,
    pub(super) targets: u32,
    /// True when at least one hit got a `bonus_vs` damage multiplier.
    pub(super) bonus: bool,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    /// Said when every quest of the zone is done.
    pub(super) zone_done: String,
    #[serde(default)]
    pub(super) npc_place: Vec<NpcPlace>,
    #[serde(default)]
    pub(super) greeting: Vec<Greeting>,
    #[serde(default)]
    pub(super) quest: Vec<QuestDef>,
}

/// Where a quest NPC stands instead of their database spot.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct NpcPlace {
    pub(super) entry: u32,
    pub(super) pos: [f32; 3],
    pub(super) facing: f32,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Greeting {
    pub(super) entry: u32,
    pub(super) text: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct QuestDef {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) giver: u32,
    pub(super) ender: u32,
    #[serde(default)]
    pub(super) requires: Vec<String>,
    /// The recommended combat level.
    pub(super) level: u32,
    pub(super) text: String,
    #[serde(default)]
    pub(super) progress: String,
    pub(super) complete: String,
    #[serde(default)]
    pub(super) hint: String,
    #[serde(default)]
    pub(super) objective: Vec<Objective>,
    #[serde(default)]
    pub(super) reward: Reward,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Objective {
    Kill {
        entry: u32,
        count: u32,
        label: String,
    },
    Collect {
        item: String,
        count: u32,
        from: Vec<u32>,
        chance: f32,
    },
    Use {
        /// An ability's key in `abilities.toml`.
        ability: String,
        count: u32,
        #[serde(default = "one")]
        min_targets: u32,
        label: String,
    },
    Level {
        skill: String,
        level: u32,
    },
}

fn one() -> u32 {
    1
}

impl Objective {
    /// The count that meets it.
    pub(super) fn need(&self) -> u32 {
        match self {
            Objective::Kill { count, .. }
            | Objective::Collect { count, .. }
            | Objective::Use { count, .. } => *count,
            Objective::Level { level, .. } => *level,
        }
    }

    /// "Young Wolf slain: 3/6".
    pub(super) fn describe(&self, have: u32) -> String {
        let have = have.min(self.need());
        match self {
            Objective::Kill { label, count, .. } | Objective::Use { label, count, .. } => {
                format!("{label}: {have}/{count}")
            }
            Objective::Collect { item, count, .. } => format!("{item}: {have}/{count}"),
            Objective::Level { skill, level } => {
                let name = Skill::from_key(skill).map_or(skill.as_str(), |s| s.name());
                format!("{name} level {have}/{level}")
            }
        }
    }

    /// What it asks, before any of it is done: "Young Wolf slain: 6".
    pub(super) fn goal(&self) -> String {
        match self {
            Objective::Kill { label, count, .. } | Objective::Use { label, count, .. } => {
                format!("{label}: {count}")
            }
            Objective::Collect { item, count, .. } => format!("{item}: {count}"),
            Objective::Level { skill, level } => {
                let name = Skill::from_key(skill).map_or(skill.as_str(), |s| s.name());
                format!("Reach {name} level {level}")
            }
        }
    }

    /// Every creature entry it asks the hero to fight.
    pub(super) fn foes(&self) -> &[u32] {
        match self {
            Objective::Kill { entry, .. } => std::slice::from_ref(entry),
            Objective::Collect { from, .. } => from,
            _ => &[],
        }
    }
}

/// Accepts either `unlock = "heroic_strike"` or `unlock = ["heroic_strike", "sinister_strike"]`.
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    match Option::<OneOrMany>::deserialize(d)? {
        None => Ok(Vec::new()),
        Some(OneOrMany::One(s)) => Ok(vec![s]),
        Some(OneOrMany::Many(v)) => Ok(v),
    }
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Reward {
    /// XP by skill key.
    #[serde(default)]
    pub(super) xp: BTreeMap<String, u64>,
    /// The ability (or abilities across kits) a trainer teaches, by key in `abilities.toml`.
    #[serde(default, deserialize_with = "one_or_many")]
    pub(super) unlock: Vec<String>,
    /// Items given into the pack, by `item_template` entry.
    #[serde(default)]
    pub(super) items: Vec<u32>,
    /// Recipes taught when the quest is handed in, by their key in `recipes.toml`.
    #[serde(default)]
    pub(super) recipes: Vec<String>,
}

impl Reward {
    /// "120 Attack XP, 80 Defence XP, learn Heroic Strike", with each item named by `item`.
    pub(super) fn describe(&self, item: impl Fn(u32) -> String) -> Vec<String> {
        let mut out = Vec::new();
        for s in Skill::ALL {
            if let Some(xp) = self.xp.get(s.key()) {
                out.push(format!("{xp} {} XP", s.name()));
            }
        }
        for key in &self.unlock {
            if let Some(a) = abilities::book().ability(key) {
                out.push(format!("New ability: {}", a.name));
            }
        }
        for e in &self.items {
            out.push(format!("Item: {}", item(*e)));
        }
        for r in &self.recipes {
            let name = craft::book()
                .recipe(r)
                .map_or(r.as_str(), |d| d.name.as_str());
            out.push(format!("Recipe: {name}"));
        }
        out
    }
}

impl Book {
    pub(super) fn northshire() -> Self {
        match toml::from_str::<Book>(NORTHSHIRE) {
            Ok(book) => {
                for problem in book.problems() {
                    error!("hearthmoor: quest content: {problem}");
                }
                book
            }
            Err(e) => {
                error!("hearthmoor: quest content unreadable: {e}");
                Book {
                    zone_done: String::new(),
                    npc_place: Vec::new(),
                    greeting: Vec::new(),
                    quest: Vec::new(),
                }
            }
        }
    }

    /// Everything wrong with the content that parsing alone does not catch.
    pub(super) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for q in &self.quest {
            if !seen.insert(q.id.as_str()) {
                out.push(format!("{}: id used twice", q.id));
            }
            for r in &q.requires {
                // Earlier only, so the chain can never loop.
                let earlier = self
                    .quest
                    .iter()
                    .take_while(|o| o.id != q.id)
                    .any(|o| &o.id == r);
                if !earlier {
                    out.push(format!("{}: requires `{r}`, not an earlier quest", q.id));
                }
            }
            if q.objective.is_empty() && q.giver == q.ender {
                out.push(format!("{}: nothing to do and nowhere to go", q.id));
            }
            if !q.objective.is_empty() && q.progress.is_empty() {
                out.push(format!("{}: objectives but no progress text", q.id));
            }
            for o in &q.objective {
                if o.need() == 0 {
                    out.push(format!("{}: an objective needs 0", q.id));
                }
                match o {
                    Objective::Use { ability, .. }
                        if abilities::book().ability(ability).is_none() =>
                    {
                        out.push(format!("{}: no ability `{ability}`", q.id));
                    }
                    Objective::Level { skill, .. } if Skill::from_key(skill).is_none() => {
                        out.push(format!("{}: no skill `{skill}`", q.id));
                    }
                    Objective::Collect { chance, from, .. }
                        if !(*chance > 0.0 && *chance <= 1.0) || from.is_empty() =>
                    {
                        out.push(format!("{}: a collect needs a source and a chance", q.id));
                    }
                    _ => {}
                }
            }
            for key in q.reward.xp.keys() {
                if Skill::from_key(key).is_none() {
                    out.push(format!("{}: reward XP for no skill `{key}`", q.id));
                }
            }
            for u in &q.reward.unlock {
                if abilities::book().ability(u).is_none() {
                    out.push(format!("{}: `{u}` is not an ability", q.id));
                }
            }
            if q.reward.items.contains(&0) {
                out.push(format!("{}: a reward item with no entry", q.id));
            }
            for r in &q.reward.recipes {
                if r.is_empty() {
                    out.push(format!("{}: a reward recipe with no key", q.id));
                } else if craft::book().recipe(r).is_none() {
                    out.push(format!("{}: `{r}` is not a recipe", q.id));
                }
            }
        }
        out
    }

    pub(super) fn quest(&self, id: &str) -> Option<&QuestDef> {
        self.quest.iter().find(|q| q.id == id)
    }

    pub(super) fn greeting(&self, entry: u32) -> Option<&str> {
        self.greeting
            .iter()
            .find(|g| g.entry == entry)
            .map(|g| g.text.as_str())
    }

    /// Every NPC a quest names.
    pub(super) fn quest_npcs(&self) -> impl Iterator<Item = u32> + '_ {
        self.quest.iter().flat_map(|q| [q.giver, q.ender])
    }

    /// Everything the content takes from the zone files: quest givers and turn-ins, greeted and
    /// placed people, kill targets and drop sources, reward items.
    pub(super) fn references(&self) -> Vec<Reference> {
        let mut out = Vec::new();
        let mut add = |kind, entry, by: String| out.push(Reference { kind, entry, by });
        for p in &self.npc_place {
            add(RefKind::Npc, p.entry, format!("npc_place {}", p.entry));
        }
        for g in &self.greeting {
            add(RefKind::Npc, g.entry, format!("greeting {}", g.entry));
        }
        for q in &self.quest {
            add(RefKind::Npc, q.giver, format!("quest {} giver", q.id));
            add(RefKind::Npc, q.ender, format!("quest {} turn-in", q.id));
            for foe in q.objective.iter().flat_map(Objective::foes) {
                add(RefKind::Creature, *foe, format!("quest {} foes", q.id));
            }
            for item in &q.reward.items {
                add(RefKind::Item, *item, format!("quest {} reward", q.id));
            }
        }
        out
    }
}

/// A kind of row in the zone files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RefKind {
    /// A person (`[[npc]]`), by creature entry.
    Npc,
    /// A creature template (`[[creature]]`).
    Creature,
    /// An item template (`[[item]]`).
    Item,
}

/// One thing the quest content takes from the zone files, and where it says so.
#[derive(Debug, PartialEq)]
pub(super) struct Reference {
    pub(super) kind: RefKind,
    pub(super) entry: u32,
    /// "quest welcome giver".
    pub(super) by: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum QState {
    /// Taken; the count per objective.
    Active(Vec<u32>),
    Done,
}

/// What a quest step means for the player, for the chronicle and the floating text.
#[derive(Debug, PartialEq)]
pub(super) enum Note {
    /// An objective moved: "Timber Wolf Pelt: 2/5". `item` when it was a drop.
    Progress { text: String, item: bool },
    /// Every objective of the quest is met.
    Ready { id: String },
}

#[derive(Resource)]
pub(super) struct Quests {
    pub(super) book: Book,
    state: BTreeMap<String, QState>,
    /// Changed since the last save.
    pub(super) dirty: bool,
    /// Bumped on every change, for the views.
    pub(super) rev: u32,
    /// Free backpack slots, as [`super::realm`] last counted them: a quest whose items will not fit
    /// waits to be handed in, as a server refuses it.
    pub(super) pack_room: u32,
}

impl Quests {
    pub(super) fn new(book: Book, save: &SaveFile) -> Self {
        let mut state = BTreeMap::new();
        for q in &book.quest {
            let Some(s) = save.quests.get(&q.id) else {
                continue;
            };
            let st = if s.done {
                QState::Done
            } else {
                let mut p = s.progress.clone();
                p.resize(q.objective.len(), 0);
                QState::Active(p)
            };
            state.insert(q.id.clone(), st);
        }
        Self {
            book,
            state,
            dirty: false,
            rev: 1,
            pack_room: u32::MAX,
        }
    }

    pub(super) fn write_save(&self, save: &mut SaveFile) {
        save.quests = self
            .state
            .iter()
            .map(|(id, s)| {
                let qs = match s {
                    QState::Done => QuestSave {
                        done: true,
                        progress: Vec::new(),
                    },
                    QState::Active(p) => QuestSave {
                        done: false,
                        progress: p.clone(),
                    },
                };
                (id.clone(), qs)
            })
            .collect();
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.rev = self.rev.wrapping_add(1);
    }

    #[cfg(test)]
    pub(super) fn state(&self, id: &str) -> Option<&QState> {
        self.state.get(id)
    }

    pub(super) fn is_done(&self, id: &str) -> bool {
        self.state.get(id) == Some(&QState::Done)
    }

    /// The ids of every quest handed in.
    pub(super) fn done_ids(&self) -> impl Iterator<Item = String> + '_ {
        self.state
            .iter()
            .filter(|(_, s)| **s == QState::Done)
            .map(|(id, _)| id.clone())
    }

    /// Not taken yet, and everything it requires is done.
    pub(super) fn available(&self, q: &QuestDef) -> bool {
        !self.state.contains_key(&q.id) && q.requires.iter().all(|r| self.is_done(r))
    }

    /// The count toward objective `i`: the stored count, or the skill's level for a level goal.
    pub(super) fn have(&self, q: &QuestDef, i: usize, skills: &Skills) -> u32 {
        match (q.objective.get(i), self.state.get(&q.id)) {
            (Some(Objective::Level { skill, .. }), Some(QState::Active(_))) => {
                Skill::from_key(skill).map_or(0, |s| skills.level(s))
            }
            (Some(_), Some(QState::Active(p))) => p.get(i).copied().unwrap_or(0),
            (Some(o), Some(QState::Done)) => o.need(),
            _ => 0,
        }
    }

    /// Taken, and every objective met.
    pub(super) fn ready(&self, q: &QuestDef, skills: &Skills) -> bool {
        matches!(self.state.get(&q.id), Some(QState::Active(_)))
            && (0..q.objective.len()).all(|i| self.have(q, i, skills) >= q.objective[i].need())
    }

    /// The quests taken and not handed in, in the book's order.
    pub(super) fn active(&self) -> impl Iterator<Item = &QuestDef> {
        self.book
            .quest
            .iter()
            .filter(|q| matches!(self.state.get(&q.id), Some(QState::Active(_))))
    }

    /// What `npc` offers now.
    pub(super) fn offers_at(&self, npc: u32) -> Vec<&QuestDef> {
        self.book
            .quest
            .iter()
            .filter(|q| q.giver == npc && self.available(q))
            .collect()
    }

    /// The taken quests `npc` takes back.
    pub(super) fn turn_ins_at(&self, npc: u32) -> Vec<&QuestDef> {
        self.active().filter(|q| q.ender == npc).collect()
    }

    pub(super) fn accept(&mut self, id: &str) -> bool {
        let Some(q) = self.book.quest(id) else {
            return false;
        };
        if !self.available(q) {
            return false;
        }
        let n = q.objective.len();
        self.state
            .insert(id.to_string(), QState::Active(vec![0; n]));
        self.touch();
        true
    }

    /// Hands the quest in; true when it was ready. The caller pays the reward.
    pub(super) fn complete(&mut self, id: &str, skills: &Skills) -> bool {
        let Some(q) = self.book.quest(id) else {
            return false;
        };
        if !self.ready(q, skills) {
            return false;
        }
        self.state.insert(id.to_string(), QState::Done);
        self.touch();
        true
    }

    /// Bumps objective `i` of quest `qi` by one when it still wants it; the note it makes.
    fn bump(&mut self, qi: usize, i: usize, skills: &Skills, item: bool) -> Vec<Note> {
        let q = &self.book.quest[qi];
        let need = q.objective[i].need();
        let Some(QState::Active(p)) = self.state.get_mut(&q.id) else {
            return Vec::new();
        };
        if p[i] >= need {
            return Vec::new();
        }
        p[i] += 1;
        let text = q.objective[i].describe(p[i]);
        let id = q.id.clone();
        self.touch();
        let mut notes = vec![Note::Progress { text, item }];
        let q = &self.book.quest[qi];
        if self.ready(q, skills) {
            notes.push(Note::Ready { id });
        }
        notes
    }

    /// A kill: kill objectives count it, collect objectives roll for a drop.
    pub(super) fn on_kill(&mut self, entry: u32, rng: &mut Rng, skills: &Skills) -> Vec<Note> {
        let mut notes = Vec::new();
        for qi in 0..self.book.quest.len() {
            for i in 0..self.book.quest[qi].objective.len() {
                let (hit, item) = match &self.book.quest[qi].objective[i] {
                    Objective::Kill { entry: e, .. } => (*e == entry, false),
                    Objective::Collect { from, chance, .. } => {
                        (from.contains(&entry) && rng.unit() < *chance, true)
                    }
                    _ => (false, false),
                };
                if hit {
                    notes.extend(self.bump(qi, i, skills, item));
                }
            }
        }
        notes
    }

    pub(super) fn on_ability(&mut self, ability: &str, targets: u32, skills: &Skills) -> Vec<Note> {
        let mut notes = Vec::new();
        for qi in 0..self.book.quest.len() {
            for i in 0..self.book.quest[qi].objective.len() {
                let hit = matches!(
                    &self.book.quest[qi].objective[i],
                    Objective::Use { ability: a, min_targets, .. }
                        if a == ability && targets >= *min_targets
                );
                if hit {
                    notes.extend(self.bump(qi, i, skills, false));
                }
            }
        }
        notes
    }

    /// Level goals are read live; this notices the moment one is reached.
    pub(super) fn on_level(&mut self, skill: Skill, skills: &Skills) -> Vec<Note> {
        let mut notes = Vec::new();
        let mut changed = false;
        for q in self.active() {
            for (i, o) in q.objective.iter().enumerate() {
                if let Objective::Level { skill: s, level } = o {
                    if Skill::from_key(s) == Some(skill) && skills.level(skill) == *level {
                        notes.push(Note::Progress {
                            text: o.describe(self.have(q, i, skills)),
                            item: false,
                        });
                        changed = true;
                        if self.ready(q, skills) {
                            notes.push(Note::Ready { id: q.id.clone() });
                        }
                    }
                }
            }
        }
        if changed {
            self.rev = self.rev.wrapping_add(1);
        }
        notes
    }

    /// Taught: no quest teaches the ability, or one that does is handed in. Its skill level is a
    /// separate gate ([`super::abilities::AbilityDef::unlocked_at`]).
    pub(super) fn unlocked(&self, ability: &str) -> bool {
        let mut teachers = self
            .book
            .quest
            .iter()
            .filter(|q| q.reward.unlock.iter().any(|u| u == ability))
            .peekable();
        teachers.peek().is_none() || teachers.any(|q| self.is_done(&q.id))
    }

    pub(super) fn all_done(&self) -> bool {
        !self.book.quest.is_empty() && self.book.quest.iter().all(|q| self.is_done(&q.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        toml::from_str(NORTHSHIRE).expect("Northshire's quests parse")
    }

    fn fresh() -> (Quests, Skills) {
        let save = SaveFile::default();
        (Quests::new(book(), &save), Skills::from_save(&save))
    }

    #[test]
    fn the_northshire_content_is_sound() {
        let b = book();
        assert_eq!(b.problems(), Vec::<String>::new());
        assert!(b.quest.len() >= 10, "a full tutorial chain");
        // Every NPC with a quest gets a greeting.
        for npc in b.quest_npcs() {
            assert!(b.greeting(npc).is_some(), "npc {npc} has no greeting");
        }
    }

    #[test]
    fn the_first_quest_is_open_and_the_rest_wait() {
        let (q, _) = fresh();
        let open: Vec<_> = q
            .book
            .quest
            .iter()
            .filter(|d| q.available(d))
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(open, ["welcome"]);
    }

    #[test]
    fn a_talk_quest_is_ready_on_accept_and_opens_the_next() {
        let (mut q, s) = fresh();
        assert!(q.accept("welcome"));
        assert!(!q.accept("welcome"), "only once");
        let welcome = q.book.quest("welcome").unwrap();
        assert!(q.ready(welcome, &s));
        assert_eq!(q.turn_ins_at(197).len(), 1);
        assert!(q.complete("welcome", &s));
        assert!(q.is_done("welcome"));
        assert_eq!(q.offers_at(197)[0].id, "wolves");
    }

    #[test]
    fn kills_count_up_to_the_need_and_then_say_ready() {
        let (mut q, s) = fresh();
        let mut rng = Rng::default();
        q.accept("welcome");
        q.complete("welcome", &s);
        q.accept("wolves");
        for _ in 0..5 {
            let notes = q.on_kill(299, &mut rng, &s);
            assert_eq!(notes.len(), 1);
        }
        assert!(!q.complete("wolves", &s), "five of six");
        let notes = q.on_kill(299, &mut rng, &s);
        assert_eq!(
            notes,
            [
                Note::Progress {
                    text: "Young Wolf slain: 6/6".into(),
                    item: false
                },
                Note::Ready {
                    id: "wolves".into()
                }
            ]
        );
        assert!(q.on_kill(299, &mut rng, &s).is_empty(), "no seventh");
        assert!(q.on_kill(6, &mut rng, &s).is_empty(), "wrong creature");
        assert!(q.complete("wolves", &s));
    }

    #[test]
    fn drops_roll_and_fill() {
        let (mut q, s) = fresh();
        let mut rng = Rng::default();
        for id in ["welcome", "wolves"] {
            q.accept(id);
            if id == "wolves" {
                for _ in 0..6 {
                    q.on_kill(299, &mut rng, &s);
                }
            }
            q.complete(id, &s);
        }
        q.accept("pelts");
        let mut kills = 0;
        while !q.ready(q.book.quest("pelts").unwrap(), &s) {
            q.on_kill(69, &mut rng, &s);
            kills += 1;
            assert!(kills < 200, "a 60% drop fills five");
        }
        assert!(kills >= 5);
    }

    #[test]
    fn ability_uses_need_enough_targets() {
        let (mut q, s) = fresh();
        q.state.insert("crowd".into(), QState::Active(vec![0]));
        assert!(q.on_ability("thunder_clap", 1, &s).is_empty());
        assert!(q.on_ability("heroic_strike", 3, &s).is_empty());
        assert_eq!(q.on_ability("thunder_clap", 2, &s).len(), 1);
    }

    #[test]
    fn level_goals_read_the_skill() {
        let (mut q, mut s) = fresh();
        q.state.insert("thunder".into(), QState::Active(vec![0]));
        let t = q.book.quest("thunder").unwrap();
        assert!(!q.ready(t, &s));
        s.add(
            Skill::Strength,
            super::super::skills::xp_for_level(5) as f32,
        );
        let notes = q.on_level(Skill::Strength, &s);
        assert!(notes.contains(&Note::Ready {
            id: "thunder".into()
        }));
        assert!(q.complete("thunder", &s));
    }

    #[test]
    fn rewards_unlock_abilities_and_name_items() {
        let (mut q, _) = fresh();
        assert!(!q.unlocked("heroic_strike"));
        assert!(!q.unlocked("sinister_strike"));
        q.state.insert("trainer".into(), QState::Done);
        assert!(q.unlocked("heroic_strike"));
        assert!(q.unlocked("sinister_strike"));
        assert!(!q.unlocked("thunder_clap"));
        // Nobody teaches Rend: its skill level is all it asks.
        assert!(q.unlocked("rend"));
        let scrap = q.book.quest("scrap").unwrap();
        let lines = scrap.reward.describe(|e| format!("#{e}"));
        assert!(lines.contains(&"Item: #1161".to_string()), "{lines:?}");
        assert!(
            lines.contains(&"Recipe: Copper Dagger".to_string()),
            "{lines:?}"
        );
        assert_eq!(scrap.reward.recipes, ["copper_dagger"]);
    }

    #[test]
    fn a_reward_naming_an_unknown_or_empty_recipe_is_a_problem() {
        let mut b = book();
        b.quest[0].reward.recipes = vec!["".into(), "mithril_sword".into()];
        let problems = b.problems().join("\n");
        assert!(problems.contains("no key"), "{problems}");
        assert!(
            problems.contains("`mithril_sword` is not a recipe"),
            "{problems}"
        );
    }

    /// Every quest past the first fight hands over a piece of real gear, and no two the same.
    #[test]
    fn the_chain_dresses_the_hero_piece_by_piece() {
        let (q, _) = fresh();
        let items: Vec<u32> = q
            .book
            .quest
            .iter()
            .flat_map(|x| x.reward.items.clone())
            .collect();
        assert!(items.len() >= 8, "{items:?}");
        let mut unique = items.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), items.len());
        assert!(q.book.quest("wolves").unwrap().reward.items.len() == 1);
    }

    #[test]
    fn progress_survives_the_save_file() {
        let (mut q, s) = fresh();
        q.accept("welcome");
        q.complete("welcome", &s);
        q.accept("wolves");
        let mut rng = Rng::default();
        q.on_kill(299, &mut rng, &s);
        q.on_kill(299, &mut rng, &s);
        let mut save = SaveFile::default();
        q.write_save(&mut save);
        let text = toml::to_string(&save).unwrap();
        let back: SaveFile = toml::from_str(&text).unwrap();
        let r = Quests::new(book(), &back);
        assert!(r.is_done("welcome"));
        assert_eq!(r.state("wolves"), Some(&QState::Active(vec![2])));
    }

    #[test]
    fn the_whole_chain_can_be_finished() {
        let (mut q, mut s) = fresh();
        let mut rng = Rng::default();
        // Hand in whatever is ready and take whatever is offered, fighting what is asked, until
        // nothing changes.
        for _ in 0..100 {
            let ids: Vec<String> = q.book.quest.iter().map(|d| d.id.clone()).collect();
            for id in &ids {
                q.accept(id);
                let def = q.book.quest(id).unwrap();
                let objectives = def.objective.clone();
                for o in &objectives {
                    match o {
                        Objective::Kill { entry, .. } => {
                            q.on_kill(*entry, &mut rng, &s);
                        }
                        Objective::Collect { from, .. } => {
                            q.on_kill(from[0], &mut rng, &s);
                        }
                        Objective::Use {
                            ability,
                            min_targets,
                            ..
                        } => {
                            q.on_ability(ability, *min_targets, &s);
                        }
                        Objective::Level { skill, level } => {
                            let sk = Skill::from_key(skill).unwrap();
                            s.add(sk, super::super::skills::xp_for_level(*level) as f32);
                        }
                    }
                }
                q.complete(id, &s);
            }
        }
        assert!(q.all_done());
        assert!(q.unlocked("thunder_clap"));
    }

    /// The Thunder Clap trainer wants Strength 5, and the use goals name abilities by key.
    #[test]
    fn the_clap_quest_asks_for_strength_and_the_use_goals_name_abilities() {
        let b = book();
        assert!(matches!(
            b.quest("thunder").unwrap().objective[..],
            [Objective::Level { ref skill, level: 5 }] if skill == "strength"
        ));
        let uses: Vec<&str> = b
            .quest
            .iter()
            .flat_map(|q| &q.objective)
            .filter_map(|o| match o {
                Objective::Use { ability, .. } => Some(ability.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(uses, ["heroic_strike", "thunder_clap"]);
    }

    #[test]
    fn a_goal_naming_an_unknown_ability_or_skill_is_a_problem() {
        let mut b = book();
        b.quest[3].objective = vec![Objective::Use {
            ability: "fireball".into(),
            count: 1,
            min_targets: 1,
            label: "x".into(),
        }];
        b.quest[4].objective = vec![Objective::Level {
            skill: "melee".into(),
            level: 3,
        }];
        let problems = b.problems().join("\n");
        assert!(problems.contains("no ability `fireball`"), "{problems}");
        assert!(problems.contains("no skill `melee`"), "{problems}");
    }
}
