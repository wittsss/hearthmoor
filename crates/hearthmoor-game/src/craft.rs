//! Data-driven crafting: the recipe book (`content/recipes.toml`, built into the binary),
//! the hero's known recipes, pure validation and execution against the backpack, and a
//! portable Bevy UI panel for Forge (smelting), Anvil (smithing), and station-less (Alchemy)
//! recipes.
//!
//! Recipes use semantic keys (`copper_ore`, `smelt_copper`, `forge`, `anvil`, `peacebloom`);
//! the client item entries live only in `[item_map]` inside `recipes.toml`.

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use benilla_app::host::{OfflineLink, RepairTables};
use bevy::prelude::*;
use serde::Deserialize;

use super::data::{ItemDef, Zone};
use super::durability::{self, AnvilRefusal};
use super::gather::{self, CraftingStation, GatherEvent, StationClicked};
use super::hero::Hero;
use super::inventory::{Change, Inventory, PACK_FIRST};
use super::quests::Quests;
use super::realm::{self, Belongings};
use super::settings::SettingsMenu;
use super::skills::{Skill, Skills};
use super::sounds;
use super::ui::{panel, rgb, text, Chronicle, DIM, GOLD, TEXT};
use super::units::{self, Fx};

const DATA: &str = include_str!("content/recipes.toml");

const GREEN: u32 = 0x7CDB6A;
const ERR_COLOR: u32 = 0xE06A5A;
const BTN_ACTIVE_BG: u32 = 0x4A3214;
const BTN_BG: u32 = 0x261A10;
const BTN_DISABLED_BG: u32 = 0x1A130D;
const BTN_BORDER: u32 = 0x8A6A3A;
const CARD_BG: u32 = 0x120D08;
const CARD_BORDER: u32 = 0x523E22;

/// A crafting station kind.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "snake_case")]
pub(super) enum StationKind {
    Forge,
    Anvil,
}

impl StationKind {
    pub(super) const ALL: [StationKind; 2] = [StationKind::Forge, StationKind::Anvil];

    pub(super) fn name(self) -> &'static str {
        match self {
            StationKind::Forge => "Forge",
            StationKind::Anvil => "Anvil",
        }
    }

    fn heading(self) -> &'static str {
        match self {
            StationKind::Forge => "Forge — Smelting",
            StationKind::Anvil => "Anvil — Smithing",
        }
    }

    pub(super) fn to_gather(self) -> gather::StationKind {
        match self {
            StationKind::Forge => gather::StationKind::Forge,
            StationKind::Anvil => gather::StationKind::Anvil,
        }
    }
}

impl From<gather::StationKind> for StationKind {
    fn from(kind: gather::StationKind) -> Self {
        match kind {
            gather::StationKind::Forge => StationKind::Forge,
            gather::StationKind::Anvil => StationKind::Anvil,
        }
    }
}

/// One reagent input or crafted output stack.
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Ingredient {
    pub(super) item: String,
    pub(super) count: u32,
}

/// A single crafting recipe loaded from `content/recipes.toml`.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct RecipeDef {
    pub(super) key: String,
    pub(super) name: String,
    /// Semantic skill key (e.g. `"mining"`, `"blacksmithing"`, `"alchemy"`).
    pub(super) skill: String,
    pub(super) level: u32,
    /// Required crafting station, or `None` when the recipe crafts anywhere.
    #[serde(default)]
    pub(super) station: Option<StationKind>,
    #[serde(default)]
    pub(super) default_known: bool,
    pub(super) inputs: Vec<Ingredient>,
    pub(super) output: Ingredient,
    pub(super) xp: f32,
}

/// The parsed recipe book and its semantic-key-to-client-entry mapping.
#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct RecipeBook {
    #[serde(default)]
    pub(super) item_map: BTreeMap<String, u32>,
    #[serde(default)]
    pub(super) recipe: Vec<RecipeDef>,
}

impl RecipeBook {
    pub(super) fn recipe(&self, key: &str) -> Option<&RecipeDef> {
        self.recipe.iter().find(|r| r.key == key)
    }

    pub(super) fn item_entry(&self, item_key: &str) -> Option<u32> {
        self.item_map.get(item_key).copied()
    }

    pub(super) fn recipes_at(&self, station: Option<StationKind>) -> Vec<&RecipeDef> {
        let mut out: Vec<_> = self
            .recipe
            .iter()
            .filter(|r| r.station == station)
            .collect();
        out.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.name.cmp(&b.name)));
        out
    }

    pub(super) fn default_known(&self) -> impl Iterator<Item = &str> {
        self.recipe
            .iter()
            .filter(|r| r.default_known)
            .map(|r| r.key.as_str())
    }

    /// Everything wrong with the data that parsing alone does not catch.
    pub(super) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (key, &entry) in &self.item_map {
            if key.is_empty() {
                out.push("item_map: empty item key".into());
            }
            if entry == 0 {
                out.push(format!("item_map: `{key}` has entry 0"));
            }
        }
        let mut seen = HashSet::new();
        for r in &self.recipe {
            if r.key.is_empty() {
                out.push("recipe: empty key".into());
            } else if !seen.insert(r.key.as_str()) {
                out.push(format!("{}: key used twice", r.key));
            }
            if r.name.is_empty() {
                out.push(format!("{}: empty name", r.key));
            }
            if r.skill.is_empty() {
                out.push(format!("{}: empty skill", r.key));
            }
            if r.level == 0 {
                out.push(format!("{}: level must be at least 1", r.key));
            }
            if !r.xp.is_finite() || r.xp < 0.0 {
                out.push(format!("{}: invalid xp {}", r.key, r.xp));
            }
            if r.inputs.is_empty() {
                out.push(format!("{}: no inputs", r.key));
            }
            for input in &r.inputs {
                if input.count == 0 {
                    out.push(format!("{}: input `{}` has count 0", r.key, input.item));
                }
                if !self.item_map.contains_key(&input.item) {
                    out.push(format!(
                        "{}: input `{}` missing from item_map",
                        r.key, input.item
                    ));
                }
            }
            if r.output.count == 0 {
                out.push(format!("{}: output `{}` has count 0", r.key, r.output.item));
            }
            if !self.item_map.contains_key(&r.output.item) {
                out.push(format!(
                    "{}: output `{}` missing from item_map",
                    r.key, r.output.item
                ));
            }
        }
        out
    }
}

/// The recipes, parsed once.
pub(super) fn book() -> &'static RecipeBook {
    static BOOK: LazyLock<RecipeBook> =
        LazyLock::new(|| match toml::from_str::<RecipeBook>(DATA) {
            Ok(b) => {
                for problem in b.problems() {
                    error!("hearthmoor: recipe data: {problem}");
                }
                b
            }
            Err(e) => {
                error!("hearthmoor: recipe data unreadable: {e}");
                RecipeBook::default()
            }
        });
    &BOOK
}

/// Title-cases a semantic key (`"copper_bar"` -> `"Copper Bar"`) as a display fallback.
fn pretty_key(key: &str) -> String {
    key.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().collect::<String>();
                    word.push_str(chars.as_str());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Display name for a semantic item key, preferring the loaded zone's item template name.
fn item_label(recipe_book: &RecipeBook, zone: &Zone, item_key: &str) -> String {
    recipe_book
        .item_entry(item_key)
        .and_then(|entry| zone.item(entry))
        .map_or_else(|| pretty_key(item_key), |def| def.name.clone())
}

/// The hero's known recipes, seeded with `default_known` entries and quest rewards.
#[derive(Resource, Debug, Clone)]
pub(super) struct KnownRecipes {
    keys: HashSet<String>,
    /// Bumped on every newly learned recipe so the crafting UI refreshes.
    pub(super) rev: u32,
}

impl KnownRecipes {
    pub(super) fn seeded(recipe_book: &RecipeBook) -> Self {
        Self {
            keys: recipe_book.default_known().map(str::to_string).collect(),
            rev: 1,
        }
    }

    /// Reconstructs known recipes from a saved list of recipe keys, plus any `default_known`
    /// recipes from the current book.
    #[allow(dead_code)]
    pub(super) fn from_saved(saved: &[String]) -> Self {
        let recipe_book = book();
        let mut known = Self::seeded(recipe_book);
        for key in saved {
            if recipe_book.recipe(key).is_some() {
                known.keys.insert(key.clone());
            }
        }
        known
    }

    /// Sorted list of known recipe keys for persistence.
    #[allow(dead_code)]
    pub(super) fn to_saved(&self) -> Vec<String> {
        let mut out: Vec<String> = self.keys.iter().cloned().collect();
        out.sort();
        out
    }

    pub(super) fn knows(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    pub(super) fn learn(&mut self, key: impl Into<String>) -> bool {
        let inserted = self.keys.insert(key.into());
        if inserted {
            self.rev = self.rev.wrapping_add(1);
        }
        inserted
    }

    /// Learns every recipe granted by already-completed quests; returns newly learned keys.
    pub(super) fn sync_from_quests(&mut self, quests: &Quests) -> Vec<String> {
        let mut learned = Vec::new();
        for id in quests.done_ids() {
            if let Some(q) = quests.book.quest(&id) {
                for r in &q.reward.recipes {
                    if book().recipe(r).is_some() && self.learn(r.clone()) {
                        learned.push(r.clone());
                    }
                }
            }
        }
        learned
    }
}

/// Emitted when a recipe finishes crafting so skills can award crafting XP.
#[derive(Message, Clone, Debug, PartialEq)]
pub(super) struct CraftEvent {
    pub(super) recipe_key: String,
    pub(super) skill_key: String,
    pub(super) xp: f32,
    pub(super) output_entry: u32,
    pub(super) output_count: u32,
}

/// Requests opening the crafting UI for a specific station kind, or `None` for station-less
/// recipes (e.g. Alchemy).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OpenCraftPanel {
    pub(super) station: Option<StationKind>,
}

/// Why a recipe cannot be crafted right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CraftRefusal {
    UnknownRecipe,
    SkillTooLow {
        required: u32,
        current: u32,
    },
    WrongStation {
        required: StationKind,
        current: Option<StationKind>,
    },
    MissingReagents {
        /// `(item_key, have, need)`.
        missing: Vec<(String, u32, u32)>,
    },
    PackFull,
}

impl CraftRefusal {
    fn reason(&self, skill_name: &str, label: impl Fn(&str) -> String) -> String {
        match self {
            CraftRefusal::UnknownRecipe => "Recipe not learned".into(),
            CraftRefusal::SkillTooLow { required, current } => {
                format!("Need {skill_name} {required} (have {current})")
            }
            CraftRefusal::WrongStation { required, .. } => {
                format!("Requires {}", required.name())
            }
            CraftRefusal::MissingReagents { missing } => {
                let parts: Vec<String> = missing
                    .iter()
                    .map(|(item, have, need)| format!("{} ({have}/{need})", label(item)))
                    .collect();
                format!("Need {}", parts.join(", "))
            }
            CraftRefusal::PackFull => "Your pack is full: make room to craft.".into(),
        }
    }
}

/// Pure check for whether `recipe` may be crafted right now.
pub(super) fn can_craft(
    recipe: &RecipeDef,
    known: bool,
    skill_level: u32,
    at_station: Option<StationKind>,
    count_fn: impl Fn(&str) -> u32,
    has_pack_room: bool,
) -> Result<(), CraftRefusal> {
    if !known {
        return Err(CraftRefusal::UnknownRecipe);
    }
    if let Some(required) = recipe.station {
        if at_station != Some(required) {
            return Err(CraftRefusal::WrongStation {
                required,
                current: at_station,
            });
        }
    }
    if skill_level < recipe.level {
        return Err(CraftRefusal::SkillTooLow {
            required: recipe.level,
            current: skill_level,
        });
    }
    let mut totals: BTreeMap<&str, u32> = BTreeMap::new();
    for input in &recipe.inputs {
        *totals.entry(input.item.as_str()).or_insert(0) += input.count;
    }
    let mut missing = Vec::new();
    for (item, need) in totals {
        let have = count_fn(item);
        if have < need {
            missing.push((item.to_string(), have, need));
        }
    }
    if !missing.is_empty() {
        return Err(CraftRefusal::MissingReagents { missing });
    }
    if !has_pack_room {
        return Err(CraftRefusal::PackFull);
    }
    Ok(())
}

/// Counts how many of `entry` are in the backpack (equipment slots are never consumed).
pub(super) fn pack_count(inv: &Inventory, entry: u32) -> u32 {
    inv.items()
        .filter(|(slot, st)| *slot >= PACK_FIRST && st.entry == entry)
        .map(|(_, st)| st.count)
        .sum()
}

/// Whether `inv` has room for `recipe`'s output after consuming its reagent inputs.
pub(super) fn has_pack_room(
    recipe_book: &RecipeBook,
    recipe: &RecipeDef,
    inv: &Inventory,
    defs: &[ItemDef],
) -> bool {
    let mut trial = inv.clone();
    for input in &recipe.inputs {
        if let Some(entry) = recipe_book.item_entry(&input.item) {
            consume_from_pack(&mut trial, entry, input.count);
        }
    }
    recipe_book
        .item_entry(&recipe.output.item)
        .is_some_and(|e| trial.add(defs, e, recipe.output.count).is_ok())
}

/// Removes `count` of `entry` from backpack slots, returning the resulting [`Change`].
pub(super) fn consume_from_pack(inv: &mut Inventory, entry: u32, mut count: u32) -> Change {
    let mut merged = Change::default();
    let slots: Vec<(u8, u32)> = inv
        .items()
        .filter(|(slot, st)| *slot >= PACK_FIRST && st.entry == entry)
        .map(|(slot, st)| (slot, st.count))
        .collect();
    for (slot, have) in slots {
        if count == 0 {
            break;
        }
        let take = count.min(have);
        if let Ok(ch) = inv.destroy(slot, take) {
            merge_change(&mut merged, ch);
            count -= take;
        }
    }
    merged
}

fn merge_change(dst: &mut Change, src: Change) {
    dst.created.extend(src.created);
    dst.destroyed.extend(src.destroyed);
    dst.recounted.extend(src.recounted);
    if !dst.destroyed.is_empty() {
        let dead: HashSet<u64> = dst.destroyed.iter().copied().collect();
        dst.recounted.retain(|st| !dead.contains(&st.guid));
    }
}

/// Applies `recipe` atomically against `inv`: consumes reagents, adds the output, and returns
/// the [`CraftEvent`] plus the inventory [`Change`]. On any refusal, `inv` is untouched.
pub(super) fn execute_craft(
    recipe_book: &RecipeBook,
    recipe: &RecipeDef,
    known: bool,
    skill_level: u32,
    at_station: Option<StationKind>,
    inv: &mut Inventory,
    defs: &[ItemDef],
) -> Result<(CraftEvent, Change), CraftRefusal> {
    let Some(output_entry) = recipe_book.item_entry(&recipe.output.item) else {
        return Err(CraftRefusal::UnknownRecipe);
    };
    let count_in_inv = |item_key: &str| {
        recipe_book
            .item_entry(item_key)
            .map_or(0, |entry| pack_count(inv, entry))
    };

    // Validate everything except pack room first so we don't clone for obvious refusals.
    can_craft(recipe, known, skill_level, at_station, count_in_inv, true)?;

    // Test consumption + output on a clone so full-pack checks account for slots freed by
    // consuming whole reagent stacks, and any failure leaves `inv` untouched.
    let mut trial = inv.clone();
    let mut change = Change::default();
    for input in &recipe.inputs {
        let Some(entry) = recipe_book.item_entry(&input.item) else {
            return Err(CraftRefusal::UnknownRecipe);
        };
        merge_change(
            &mut change,
            consume_from_pack(&mut trial, entry, input.count),
        );
    }
    match trial.add(defs, output_entry, recipe.output.count) {
        Ok(added) => merge_change(&mut change, added),
        Err(refused) => {
            if refused.code == super::inventory::err::INVENTORY_FULL {
                return Err(CraftRefusal::PackFull);
            }
            error!(
                "hearthmoor: craft `{}` failed adding item {output_entry}: code {}",
                recipe.key, refused.code
            );
            return Err(CraftRefusal::UnknownRecipe);
        }
    }

    *inv = trial;
    let event = CraftEvent {
        recipe_key: recipe.key.clone(),
        skill_key: recipe.skill.clone(),
        xp: recipe.xp,
        output_entry,
        output_count: recipe.output.count,
    };
    Ok((event, change))
}

/// Current level of a semantic skill key; defaults to 1 until that skill is added to `skills.rs`.
fn skill_level(skills: &Skills, key: &str) -> u32 {
    Skill::from_key(key).map_or(1, |s| skills.level(s))
}

fn skill_name(key: &str) -> String {
    Skill::from_key(key).map_or_else(|| pretty_key(key), |s| s.name().to_string())
}

fn format_xp(xp: f32) -> String {
    if (xp.fract()).abs() < f32::EPSILON {
        format!("{xp:.0}")
    } else {
        format!("{xp:.1}")
    }
}

fn tab_name(station: Option<StationKind>) -> &'static str {
    match station {
        None => "Alchemy",
        Some(s) => s.name(),
    }
}

fn tab_heading(station: Option<StationKind>) -> &'static str {
    match station {
        None => "Alchemy — Brewing",
        Some(s) => s.heading(),
    }
}

/// The crafting tabs usable where the hero stands: any nearby station plus station-less recipes.
pub(super) fn usable_tabs(near_station: impl Fn(StationKind) -> bool) -> Vec<Option<StationKind>> {
    let mut tabs = Vec::with_capacity(StationKind::ALL.len() + 1);
    for kind in StationKind::ALL {
        if near_station(kind) {
            tabs.push(Some(kind));
        }
    }
    tabs.push(None);
    tabs
}

/// Resolves the active tab to one usable where the hero stands, falling back to station-less
/// recipes when the hero walks away from a station.
fn active_tab(
    requested: Option<StationKind>,
    usable: &[Option<StationKind>],
) -> Option<StationKind> {
    if usable.contains(&requested) {
        requested
    } else {
        None
    }
}

/// State of the toggleable crafting UI panel (Forge, Anvil, or station-less Alchemy).
#[derive(Resource, Default)]
pub(super) struct CraftPanel {
    pub(super) open: bool,
    pub(super) station: Option<StationKind>,
    /// Showing the Anvil's Repair tab (worn gear mended with bars) instead of its recipes.
    pub(super) repair: bool,
    pub(super) rev: u32,
}

impl CraftPanel {
    pub(super) fn open(&mut self, station: Option<StationKind>) {
        if !self.open || self.station != station || self.repair {
            self.open = true;
            self.station = station;
            self.repair = false;
            self.rev = self.rev.wrapping_add(1);
        }
    }

    /// Opens the Anvil's Repair tab.
    pub(super) fn open_repair(&mut self) {
        if !self.open || !self.repair || self.station != Some(StationKind::Anvil) {
            self.open = true;
            self.station = Some(StationKind::Anvil);
            self.repair = true;
            self.rev = self.rev.wrapping_add(1);
        }
    }

    pub(super) fn close(&mut self) {
        if self.open {
            self.open = false;
            self.station = None;
            self.repair = false;
            self.rev = self.rev.wrapping_add(1);
        }
    }

    pub(super) fn toggle(&mut self, default_station: Option<StationKind>) {
        if self.open {
            self.close();
        } else {
            self.open(default_station);
        }
    }
}

#[derive(Component)]
pub(super) struct CraftPanelRoot;

#[derive(Component, Clone, Debug)]
pub(super) enum CraftAction {
    SwitchStation(Option<StationKind>),
    /// The Anvil's Repair tab.
    SwitchRepair,
    Craft(String),
    /// Mend the worn item in this slot, or (`None`) everything the smith may.
    Repair(Option<u8>),
    Close,
}

pub(super) fn setup(mut commands: Commands) {
    commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(260.0),
            top: Val::Px(96.0),
            width: Val::Px(460.0),
            padding: UiRect::all(Val::Px(16.0)),
            row_gap: Val::Px(10.0),
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        }),
        GlobalZIndex(410),
        CraftPanelRoot,
    ));
}

fn font(assets: &AssetServer) -> Handle<Font> {
    assets.load("mpq://Fonts/FRIZQT__.TTF")
}

/// Learns recipes granted when quests are completed (quests already done at boot are silent).
pub(super) fn sync_quest_recipes(
    quests: Res<Quests>,
    mut known: ResMut<KnownRecipes>,
    mut chronicle: ResMut<Chronicle>,
    mut seen: Local<Option<(u32, HashSet<String>)>>,
) {
    let (seen_rev, handled) = seen.get_or_insert_with(|| (quests.rev, quests.done_ids().collect()));
    if *seen_rev == quests.rev {
        return;
    }
    *seen_rev = quests.rev;
    for id in quests.done_ids().collect::<Vec<_>>() {
        if handled.insert(id.clone()) {
            if let Some(q) = quests.book.quest(&id) {
                for key in &q.reward.recipes {
                    if let Some(def) = book().recipe(key) {
                        if known.learn(key.clone()) {
                            chronicle.say(format!("Learned recipe: {}!", def.name), GOLD);
                        }
                    }
                }
            }
        }
    }
}

/// Opens the panel on [`OpenCraftPanel`] or [`StationClicked`] messages, toggles on `K`
/// (opening to station-less Alchemy recipes, alongside any nearby station tabs), and closes on
/// `Escape`.
pub(super) fn panel_input(
    keys: Res<ButtonInput<KeyCode>>,
    settings_menu: Option<Res<SettingsMenu>>,
    mut open_events: MessageReader<OpenCraftPanel>,
    mut station_clicks: MessageReader<StationClicked>,
    mut panel: ResMut<CraftPanel>,
) {
    for ev in station_clicks.read() {
        let station: StationKind = ev.kind.into();
        panel.open(Some(station));
    }
    for ev in open_events.read() {
        panel.open(ev.station);
    }
    if settings_menu.is_some_and(|m| m.blocks_abilities()) {
        return;
    }
    if keys.just_pressed(KeyCode::KeyK) {
        panel.toggle(None);
    } else if keys.just_pressed(KeyCode::Escape) && panel.open {
        panel.close();
    }
}

/// Applies gathering and crafting XP from [`GatherEvent`] and [`CraftEvent`] messages and
/// announces any level-ups.
pub(super) fn apply_profession_xp(
    mut gather_events: MessageReader<GatherEvent>,
    mut craft_events: MessageReader<CraftEvent>,
    mut skills: ResMut<Skills>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    hero: Query<Entity, With<Hero>>,
) {
    let hero_e = hero.single().ok();
    let mut award = |skill: Skill, xp: f32| {
        if let Some((_, level)) = skills.add(skill, xp) {
            if let Some(e) = hero_e {
                fx.word(e, format!("{} {level}!", skill.name()), units::COLOR_LEVEL);
            }
            chronicle.say(format!("{} reached level {level}!", skill.name()), 0xF2CF6B);
            chronicle.cue(sounds::LEVEL_UP);
        }
    };
    for ev in gather_events.read() {
        if let Some(skill) = Skill::from_key(&ev.skill) {
            award(skill, ev.xp);
        }
    }
    for ev in craft_events.read() {
        if let Some(skill) = Skill::from_key(&ev.skill_key) {
            award(skill, ev.xp);
        }
    }
}

/// Handles clicks inside the crafting panel and executes crafting atomically.
#[allow(clippy::too_many_arguments)]
pub(super) fn panel_actions(
    actions: Query<(&Interaction, &CraftAction), Changed<Interaction>>,
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    skills: Res<Skills>,
    known: Res<KnownRecipes>,
    hero: Query<&Transform, With<Hero>>,
    stations: Query<(&Transform, &CraftingStation)>,
    mut panel: ResMut<CraftPanel>,
    mut belongings: ResMut<Belongings>,
    mut chronicle: ResMut<Chronicle>,
    mut craft_events: MessageWriter<CraftEvent>,
    tables: Option<Res<RepairTables>>,
) {
    if !panel.open {
        return;
    }
    let pressed = actions
        .iter()
        .find(|(i, _)| **i == Interaction::Pressed)
        .map(|(_, a)| a.clone());
    let Some(action) = pressed else { return };

    match action {
        CraftAction::Close => panel.close(),
        CraftAction::SwitchStation(next) => panel.open(next),
        CraftAction::SwitchRepair => panel.open_repair(),
        CraftAction::Repair(slot) => {
            let at_anvil = hero.single().ok().is_some_and(|tf| {
                gather::near_station(tf.translation, gather::StationKind::Anvil, stations.iter())
            });
            if !at_anvil {
                chronicle.say("Cannot repair: you are not at an anvil.", ERR_COLOR);
                return;
            }
            if repair_at_anvil(
                link.as_deref(),
                tables.as_deref(),
                &zone,
                &skills,
                &mut belongings,
                &mut chronicle,
                &mut craft_events,
                slot,
            )
            .is_some()
            {
                panel.rev = panel.rev.wrapping_add(1);
            }
        }
        CraftAction::Craft(key) => {
            let Some(recipe) = book().recipe(&key) else {
                chronicle.say("Unknown recipe.", ERR_COLOR);
                return;
            };
            let at_station = recipe.station.filter(|st| {
                hero.single().ok().is_some_and(|tf| {
                    gather::near_station(tf.translation, st.to_gather(), stations)
                })
            });
            if craft_recipe(
                recipe,
                at_station,
                link.as_deref(),
                &zone,
                &skills,
                &known,
                &mut belongings,
                &mut chronicle,
                &mut craft_events,
            ) {
                panel.rev = panel.rev.wrapping_add(1);
            }
        }
    }
}

/// Crafts `recipe` at `at_station` (`None` when not at a station, which station-less recipes
/// allow) as the panel's button does: [`execute_craft`] against the pack, the client's item
/// updates, the chronicle line and the [`CraftEvent`] that trains the skill. `true` when it was
/// crafted; a refusal says why in the chronicle and changes nothing.
#[allow(clippy::too_many_arguments)]
pub(super) fn craft_recipe(
    recipe: &RecipeDef,
    at_station: Option<StationKind>,
    link: Option<&OfflineLink>,
    zone: &Zone,
    skills: &Skills,
    known: &KnownRecipes,
    belongings: &mut Belongings,
    chronicle: &mut Chronicle,
    craft_events: &mut MessageWriter<CraftEvent>,
) -> bool {
    let recipe_book = book();
    let lv = skill_level(skills, &recipe.skill);
    match execute_craft(
        recipe_book,
        recipe,
        known.knows(&recipe.key),
        lv,
        at_station,
        &mut belongings.inv,
        &zone.0.item,
    ) {
        Ok((ev, change)) => {
            if let Some(link) = link {
                for msg in realm::change_events(&change, belongings, zone) {
                    let _ = link.events.send(msg);
                }
            }
            belongings.dirty = true;
            belongings.rev += 1;
            let out_name = item_label(recipe_book, zone, &recipe.output.item);
            chronicle.cue(sounds::LOOT);
            chronicle.say(
                format!(
                    "Crafted {}x {} (+{} {} XP).",
                    recipe.output.count,
                    out_name,
                    format_xp(recipe.xp),
                    skill_name(&recipe.skill)
                ),
                GREEN,
            );
            craft_events.write(ev);
            true
        }
        Err(refusal) => {
            let msg = refusal.reason(&skill_name(&recipe.skill), |k| {
                item_label(recipe_book, zone, k)
            });
            chronicle.say(format!("Cannot craft {}: {msg}.", recipe.name), ERR_COLOR);
            false
        }
    }
}

/// Mends worn gear at an anvil with bars, as the Repair tab's buttons do:
/// [`durability::anvil_repair`] against the pack, the client's item updates, the chronicle line and
/// the [`CraftEvent`] that trains Blacksmithing. The caller has checked the hero stands at an
/// anvil. `Some` when something was mended; a refusal says why in the chronicle and changes
/// nothing.
#[allow(clippy::too_many_arguments)]
pub(super) fn repair_at_anvil(
    link: Option<&OfflineLink>,
    tables: Option<&RepairTables>,
    zone: &Zone,
    skills: &Skills,
    belongings: &mut Belongings,
    chronicle: &mut Chronicle,
    craft_events: &mut MessageWriter<CraftEvent>,
    slot: Option<u8>,
) -> Option<durability::AnvilRepair> {
    let rules = durability::rules();
    let recipe_book = book();
    let level = skills.level(Skill::Blacksmithing);
    match durability::anvil_repair(rules, tables, zone, belongings, level, slot) {
        Ok(done) => {
            if let Some(link) = link {
                for msg in realm::change_events(&done.change, belongings, zone) {
                    let _ = link.events.send(msg);
                }
                for st in &done.mended {
                    let _ = link.events.send(realm::durability_event(st, zone));
                }
                let _ = link
                    .events
                    .send(benilla_protocol::SessionEvent::ObjectUpdateEnd);
            }
            let names: Vec<&str> = done
                .mended
                .iter()
                .filter_map(|st| zone.item(st.entry))
                .map(|d| d.name.as_str())
                .collect();
            chronicle.cue(sounds::LOOT);
            chronicle.say(
                format!(
                    "Repaired {} at the anvil for {}x {} (+{} {} XP).",
                    names.join(", "),
                    done.bars,
                    item_label(recipe_book, zone, &rules.bar),
                    format_xp(done.xp),
                    skill_name("blacksmithing")
                ),
                GREEN,
            );
            if !done.skipped.is_empty() {
                let names: Vec<&str> = done
                    .skipped
                    .iter()
                    .filter_map(|q| zone.item(q.entry))
                    .map(|d| d.name.as_str())
                    .collect();
                chronicle.say(
                    format!("Too fine for your skill to mend: {}.", names.join(", ")),
                    ERR_COLOR,
                );
            }
            craft_events.write(CraftEvent {
                recipe_key: "anvil_repair".into(),
                skill_key: "blacksmithing".into(),
                xp: done.xp,
                output_entry: 0,
                output_count: 0,
            });
            Some(done)
        }
        Err(refusal) => {
            let why = match refusal {
                AnvilRefusal::NothingToRepair => "Nothing you wear needs repair".to_string(),
                AnvilRefusal::SkillTooLow { required, current } => format!(
                    "Need {} {required} (have {current})",
                    skill_name("blacksmithing")
                ),
                AnvilRefusal::MissingBars { have, need } => format!(
                    "Need {} ({have}/{need})",
                    item_label(recipe_book, zone, &rules.bar)
                ),
            };
            chronicle.say(format!("Cannot repair: {why}."), ERR_COLOR);
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PanelStamp {
    repair: bool,
    panel_rev: u32,
    known_rev: u32,
    inv_rev: u32,
    near_forge: bool,
    near_anvil: bool,
}

/// The Anvil's Repair tab: a card for every worn item that has lost durability, with the bars it
/// takes and the Blacksmithing it asks, and a button to mend everything the smith may.
fn draw_repair(
    p: &mut ChildSpawnerCommands,
    f: &Handle<Font>,
    zone: &Zone,
    skills: &Skills,
    belongings: &Belongings,
    tables: Option<&RepairTables>,
) {
    let rules = durability::rules();
    let recipe_book = book();
    let level = skills.level(Skill::Blacksmithing);
    let quotes = durability::quotes(rules, tables, zone, &belongings.inv);
    let bar_entry = recipe_book.item_entry(&rules.bar);
    let have = bar_entry.map_or(0, |e| pack_count(&belongings.inv, e));
    let bar_name = item_label(recipe_book, zone, &rules.bar);
    p.spawn(text(
        f,
        format!(
            "Mend what you wear with bars instead of money.  {bar_name}: {have}  •  Blacksmithing {level}"
        ),
        12.0,
        DIM,
    ));
    if quotes.is_empty() {
        p.spawn(text(f, "Nothing you wear needs repair.", 14.0, DIM));
        return;
    }
    let doable_quotes: Vec<_> = quotes
        .iter()
        .filter(|q| q.need_skill <= level)
        .copied()
        .collect();
    let doable = durability::batch_bars(rules, &doable_quotes);
    for q in &quotes {
        let name = zone.item(q.entry).map_or("?", |d| d.name.as_str());
        let skilled = level >= q.need_skill;
        let enough = have >= q.bars;
        let ready = skilled && enough;
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(rgb(CARD_BG)),
            BorderColor::all(rgb(if ready { BTN_BORDER } else { CARD_BORDER })),
        ))
        .with_children(|card| {
            card.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn(text(f, name, 15.0, if ready { GOLD } else { TEXT }));
                row.spawn(text(
                    f,
                    format!(
                        "{} Lv {} ({level})",
                        skill_name("blacksmithing"),
                        q.need_skill
                    ),
                    12.0,
                    if skilled { GREEN } else { ERR_COLOR },
                ));
            });
            card.spawn(text(
                f,
                format!(
                    "•  {bar_name}: {have}/{}  (armorer: {})",
                    q.bars,
                    super::loot::coins(q.copper)
                ),
                13.0,
                if enough { GREEN } else { ERR_COLOR },
            ));
            let label = if !skilled {
                format!("Need {} {}", skill_name("blacksmithing"), q.need_skill)
            } else if !enough {
                format!("Need {} {bar_name}", q.bars)
            } else {
                "Repair".to_string()
            };
            repair_button(
                card,
                f,
                label,
                ready.then_some(CraftAction::Repair(Some(q.slot))),
            );
        });
    }
    if quotes.len() > 1 {
        let ready = doable > 0 && have >= doable;
        let label = if doable == 0 {
            "Nothing you may mend".to_string()
        } else if have < doable {
            format!("Need {doable} {bar_name} for all")
        } else {
            format!("Repair all ({doable} {bar_name})")
        };
        repair_button(p, f, label, ready.then_some(CraftAction::Repair(None)));
    }
}

/// A right-aligned button on a repair card: live with an action, dimmed without one.
fn repair_button(
    p: &mut ChildSpawnerCommands,
    f: &Handle<Font>,
    label: String,
    action: Option<CraftAction>,
) {
    let ready = action.is_some();
    p.spawn(Node {
        margin: UiRect::top(Val::Px(4.0)),
        justify_content: JustifyContent::FlexEnd,
        ..default()
    })
    .with_children(|row| {
        let mut btn = row.spawn((
            Button,
            Node {
                padding: UiRect::axes(Val::Px(14.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(rgb(if ready {
                BTN_ACTIVE_BG
            } else {
                BTN_DISABLED_BG
            })),
            BorderColor::all(rgb(if ready { GOLD } else { CARD_BORDER })),
            children![text(f, label, 13.0, if ready { GOLD } else { DIM })],
        ));
        if let Some(action) = action {
            btn.insert(action);
        }
    });
}

/// Rebuilds the crafting panel whenever its state, known recipes, inventory, station proximity,
/// or skills change. Lists only recipes usable where the hero stands.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_panel(
    mut commands: Commands,
    assets: Res<AssetServer>,
    zone: Res<Zone>,
    skills: Res<Skills>,
    known: Res<KnownRecipes>,
    belongings: Res<Belongings>,
    panel_state: Res<CraftPanel>,
    hero: Query<&Transform, With<Hero>>,
    stations: Query<(&Transform, &CraftingStation)>,
    tables: Option<Res<RepairTables>>,
    mut shown: Local<Option<PanelStamp>>,
    mut root: Query<(Entity, &mut Node), With<CraftPanelRoot>>,
) {
    let hero_pos = hero.single().ok().map(|tf| tf.translation);
    let near_forge = hero_pos
        .is_some_and(|pos| gather::near_station(pos, gather::StationKind::Forge, stations.iter()));
    let near_anvil = hero_pos
        .is_some_and(|pos| gather::near_station(pos, gather::StationKind::Anvil, stations.iter()));
    let repair_view = panel_state.repair && near_anvil;
    let stamp = PanelStamp {
        repair: repair_view,
        panel_rev: panel_state.rev,
        known_rev: known.rev,
        inv_rev: belongings.rev,
        near_forge,
        near_anvil,
    };
    if !skills.is_changed() && *shown == Some(stamp) {
        return;
    }
    *shown = Some(stamp);

    let Ok((root, mut node)) = root.single_mut() else {
        return;
    };
    commands.entity(root).despawn_related::<Children>();
    if !panel_state.open {
        node.display = Display::None;
        return;
    }
    node.display = Display::Flex;

    let near = |kind: StationKind| match kind {
        StationKind::Forge => near_forge,
        StationKind::Anvil => near_anvil,
    };
    let tabs = usable_tabs(near);
    let active = active_tab(panel_state.station, &tabs);

    let f = font(&assets);
    let recipe_book = book();
    let count_in_inv = |item_key: &str| {
        recipe_book
            .item_entry(item_key)
            .map_or(0, |entry| pack_count(&belongings.inv, entry))
    };

    commands.entity(root).with_children(|p| {
        // Header + Close button.
        p.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn(text(
                &f,
                if repair_view {
                    "Anvil — Repair"
                } else {
                    tab_heading(active)
                },
                19.0,
                GOLD,
            ));
            hdr.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(rgb(BTN_BG)),
                BorderColor::all(rgb(BTN_BORDER)),
                CraftAction::Close,
                children![text(&f, "Close", 13.0, TEXT)],
            ));
        });

        // Usable tabs where the hero stands + hotkey hint.
        p.spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|bar| {
            bar.spawn(Node {
                column_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|tab_row| {
                for &kind in &tabs {
                    let is_active = kind == active && !repair_view;
                    tab_row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(rgb(if is_active { BTN_ACTIVE_BG } else { BTN_BG })),
                        BorderColor::all(rgb(if is_active { GOLD } else { BTN_BORDER })),
                        CraftAction::SwitchStation(kind),
                        children![text(
                            &f,
                            tab_name(kind),
                            13.0,
                            if is_active { GOLD } else { TEXT }
                        )],
                    ));
                }
                if near_anvil {
                    tab_row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(rgb(if repair_view { BTN_ACTIVE_BG } else { BTN_BG })),
                        BorderColor::all(rgb(if repair_view { GOLD } else { BTN_BORDER })),
                        CraftAction::SwitchRepair,
                        children![text(
                            &f,
                            "Repair",
                            13.0,
                            if repair_view { GOLD } else { TEXT }
                        )],
                    ));
                }
            });
            bar.spawn(text(&f, "[K] toggle  •  [Esc] close", 12.0, DIM));
        });

        if repair_view {
            draw_repair(p, &f, &zone, &skills, &belongings, tables.as_deref());
            return;
        }

        // Recipes list usable in the active view.
        let recipes: Vec<_> = recipe_book
            .recipes_at(active)
            .into_iter()
            .filter(|r| known.knows(&r.key))
            .collect();
        if recipes.is_empty() {
            p.spawn(text(&f, "No known recipes usable here.", 14.0, DIM));
            return;
        }

        for r in recipes {
            let sk_name = skill_name(&r.skill);
            let sk_level = skill_level(&skills, &r.skill);
            let has_room = has_pack_room(recipe_book, r, &belongings.inv, &zone.0.item);
            let check = can_craft(r, true, sk_level, active, count_in_inv, has_room);
            let ready = check.is_ok();
            let out_label = item_label(recipe_book, &zone, &r.output.item);

            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    row_gap: Val::Px(4.0),
                    border: UiRect::all(Val::Px(1.0)),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                BackgroundColor(rgb(CARD_BG)),
                BorderColor::all(rgb(if ready { BTN_BORDER } else { CARD_BORDER })),
            ))
            .with_children(|card| {
                // Title + skill requirement.
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn(text(
                        &f,
                        r.name.clone(),
                        15.0,
                        if ready { GOLD } else { TEXT },
                    ));
                    row.spawn(text(
                        &f,
                        format!("{sk_name} Lv {} ({sk_level})", r.level),
                        12.0,
                        if sk_level >= r.level {
                            GREEN
                        } else {
                            ERR_COLOR
                        },
                    ));
                });

                // Output + XP line.
                card.spawn(text(
                    &f,
                    format!(
                        "Makes: {}x {}  •  +{} {} XP",
                        r.output.count,
                        out_label,
                        format_xp(r.xp),
                        sk_name
                    ),
                    12.0,
                    DIM,
                ));

                // Reagent counts.
                for input in &r.inputs {
                    let have = count_in_inv(&input.item);
                    let need = input.count;
                    let enough = have >= need;
                    let name = item_label(recipe_book, &zone, &input.item);
                    card.spawn(text(
                        &f,
                        format!("•  {name}: {have}/{need}"),
                        13.0,
                        if enough { GREEN } else { ERR_COLOR },
                    ));
                }

                // Craft button (or clear refusal reason when unavailable).
                let button_label = match &check {
                    Ok(()) => "Craft".to_string(),
                    Err(refusal) => refusal.reason(&sk_name, |k| item_label(recipe_book, &zone, k)),
                };
                card.spawn(Node {
                    margin: UiRect::top(Val::Px(4.0)),
                    justify_content: JustifyContent::FlexEnd,
                    ..default()
                })
                .with_children(|row| {
                    let mut btn = row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(rgb(if ready {
                            BTN_ACTIVE_BG
                        } else {
                            BTN_DISABLED_BG
                        })),
                        BorderColor::all(rgb(if ready { GOLD } else { CARD_BORDER })),
                        children![text(&f, button_label, 13.0, if ready { GOLD } else { DIM })],
                    ));
                    if ready {
                        btn.insert(CraftAction::Craft(r.key.clone()));
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_item(entry: u32, name: &str, stackable: u32) -> ItemDef {
        ItemDef {
            entry,
            name: name.into(),
            class: 7,
            subclass: 0,
            display: 1,
            quality: 1,
            flags: 0,
            buy_price: 0,
            sell_price: 0,
            inventory_type: 0,
            item_level: 1,
            required_level: 0,
            max_count: 0,
            stackable,
            armor: 0,
            dmg_min: 0.0,
            dmg_max: 0.0,
            dmg_type: 0,
            delay_ms: 0,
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

    fn test_defs() -> Vec<ItemDef> {
        vec![
            test_item(2770, "Copper Ore", 20),
            test_item(2840, "Copper Bar", 20),
            test_item(7166, "Copper Dagger", 1),
            test_item(2844, "Copper Mace", 1),
            test_item(2651, "Flimsy Chain Bracers", 1),
            test_item(3471, "Copper Chain Vest", 1),
            test_item(10421, "Rough Copper Vest", 1),
            test_item(2447, "Peacebloom", 20),
            test_item(765, "Silverleaf", 20),
            test_item(2449, "Earthroot", 20),
            test_item(3371, "Empty Vial", 20),
            test_item(118, "Minor Healing Potion", 5),
            test_item(2454, "Elixir of Lion's Strength", 5),
            test_item(5997, "Elixir of Minor Defense", 5),
            test_item(99999, "Junk", 1),
        ]
    }

    #[test]
    fn recipes_toml_parses_and_validates_cleanly() {
        let b: RecipeBook = toml::from_str(DATA).expect("recipes.toml parses");
        assert_eq!(b.problems(), Vec::<String>::new());
        assert_eq!(b.item_entry("copper_ore"), Some(2770));
        assert_eq!(b.item_entry("copper_bar"), Some(2840));
        assert_eq!(b.item_entry("copper_dagger"), Some(7166));
        assert_eq!(b.item_entry("copper_mace"), Some(2844));
        assert_eq!(b.item_entry("copper_chain_vest"), Some(3471));
        assert_eq!(b.item_entry("rough_copper_vest"), Some(10421));
        assert_eq!(b.item_entry("flimsy_chain_bracers"), Some(2651));
        assert_eq!(b.item_entry("peacebloom"), Some(2447));
        assert_eq!(b.item_entry("silverleaf"), Some(765));
        assert_eq!(b.item_entry("earthroot"), Some(2449));
        assert_eq!(b.item_entry("empty_vial"), Some(3371));
        assert_eq!(b.item_entry("minor_healing_potion"), Some(118));
        assert_eq!(b.item_entry("elixir_of_lions_strength"), Some(2454));
        assert_eq!(b.item_entry("elixir_of_minor_defense"), Some(5997));
        assert_eq!(b.recipe.len(), 9);
    }

    #[test]
    fn recipe_validation_catches_bad_entries() {
        let mut b: RecipeBook = toml::from_str(DATA).unwrap();
        b.recipe[0].inputs[0].item = "mithril_ore".into();
        b.recipe[1].output.count = 0;
        b.recipe[2].level = 0;
        let problems = b.problems().join("\n");
        assert!(problems.contains("missing from item_map"), "{problems}");
        assert!(problems.contains("count 0"), "{problems}");
        assert!(problems.contains("at least 1"), "{problems}");
    }

    #[test]
    fn known_recipes_seeds_defaults_and_round_trips_save() {
        let b = book();
        let mut known = KnownRecipes::seeded(b);
        assert!(known.knows("smelt_copper"));
        assert!(known.knows("copper_mace"));
        assert!(known.knows("copper_chain_vest"));
        assert!(known.knows("flimsy_chain_bracers"));
        assert!(known.knows("rough_copper_vest"));
        assert!(known.knows("minor_healing_potion"));
        assert!(known.knows("elixir_of_lions_strength"));
        assert!(known.knows("elixir_of_minor_defense"));
        assert!(!known.knows("copper_dagger"));

        assert!(known.learn("copper_dagger"));
        assert!(!known.learn("copper_dagger"), "already known");
        let saved = known.to_saved();
        assert_eq!(
            saved,
            vec![
                "copper_chain_vest",
                "copper_dagger",
                "copper_mace",
                "elixir_of_lions_strength",
                "elixir_of_minor_defense",
                "flimsy_chain_bracers",
                "minor_healing_potion",
                "rough_copper_vest",
                "smelt_copper"
            ]
        );

        let restored = KnownRecipes::from_saved(&saved);
        assert!(restored.knows("copper_dagger"));
        assert_eq!(restored.to_saved(), saved);

        // Unknown keys in old saves are ignored; default_known recipes stay available.
        let with_stale = KnownRecipes::from_saved(&["removed_recipe".into()]);
        assert!(!with_stale.knows("removed_recipe"));
        assert!(with_stale.knows("smelt_copper"));
    }

    #[test]
    fn every_recipe_succeeds_and_emits_craft_event() {
        let b = book();
        let defs = test_defs();
        for recipe in &b.recipe {
            let mut inv = Inventory::default();
            for input in &recipe.inputs {
                let entry = b.item_entry(&input.item).unwrap();
                inv.add(&defs, entry, input.count).unwrap();
            }
            let (ev, change) = execute_craft(
                b,
                recipe,
                true,
                recipe.level,
                recipe.station,
                &mut inv,
                &defs,
            )
            .unwrap_or_else(|e| panic!("{} failed: {e:?}", recipe.key));

            assert_eq!(ev.recipe_key, recipe.key);
            assert_eq!(ev.skill_key, recipe.skill);
            assert_eq!(ev.xp, recipe.xp);
            assert_eq!(ev.output_entry, b.item_entry(&recipe.output.item).unwrap());
            assert_eq!(ev.output_count, recipe.output.count);

            for input in &recipe.inputs {
                let entry = b.item_entry(&input.item).unwrap();
                assert_eq!(pack_count(&inv, entry), 0, "{} input left", recipe.key);
            }
            assert_eq!(
                pack_count(&inv, ev.output_entry),
                recipe.output.count,
                "{} output missing",
                recipe.key
            );
            assert!(!change.created.is_empty() || !change.recounted.is_empty());
        }
    }

    #[test]
    fn every_refusal_path_mutates_nothing() {
        let b = book();
        let defs = test_defs();
        let dagger = b.recipe("copper_dagger").unwrap();
        let mace = b.recipe("copper_mace").unwrap();

        let snapshot = |inv: &Inventory| {
            let mut items: Vec<_> = inv.items().map(|(s, st)| (s, st.entry, st.count)).collect();
            items.sort();
            items
        };

        // Unknown recipe.
        let mut inv = Inventory::default();
        inv.add(&defs, 2840, 6).unwrap();
        let before = snapshot(&inv);
        assert_eq!(
            execute_craft(
                b,
                dagger,
                false,
                1,
                Some(StationKind::Anvil),
                &mut inv,
                &defs
            ),
            Err(CraftRefusal::UnknownRecipe)
        );
        assert_eq!(snapshot(&inv), before);

        // Wrong station.
        assert_eq!(
            execute_craft(
                b,
                dagger,
                true,
                1,
                Some(StationKind::Forge),
                &mut inv,
                &defs
            ),
            Err(CraftRefusal::WrongStation {
                required: StationKind::Anvil,
                current: Some(StationKind::Forge),
            })
        );
        assert_eq!(snapshot(&inv), before);

        // Skill too low.
        assert_eq!(
            execute_craft(b, mace, true, 4, Some(StationKind::Anvil), &mut inv, &defs),
            Err(CraftRefusal::SkillTooLow {
                required: 5,
                current: 4,
            })
        );
        assert_eq!(snapshot(&inv), before);

        // Missing reagents.
        let mut short = Inventory::default();
        short.add(&defs, 2840, 1).unwrap();
        let short_before = snapshot(&short);
        assert_eq!(
            execute_craft(
                b,
                dagger,
                true,
                1,
                Some(StationKind::Anvil),
                &mut short,
                &defs
            ),
            Err(CraftRefusal::MissingReagents {
                missing: vec![("copper_bar".into(), 1, 2)],
            })
        );
        assert_eq!(snapshot(&short), short_before);

        // Full pack (10 bars leaves 8 after crafting, so no slot opens for the dagger).
        let mut full = Inventory::default();
        full.add(&defs, 2840, 10).unwrap();
        for _ in 0..15 {
            full.add(&defs, 99999, 1).unwrap();
        }
        let full_before = snapshot(&full);
        assert_eq!(
            execute_craft(
                b,
                dagger,
                true,
                1,
                Some(StationKind::Anvil),
                &mut full,
                &defs
            ),
            Err(CraftRefusal::PackFull)
        );
        assert_eq!(snapshot(&full), full_before);
    }

    #[test]
    fn scrap_quest_reward_unlocks_copper_dagger() {
        let mut quests = Quests::new(
            super::super::quests::Book::northshire(),
            &super::super::save::SaveFile::default(),
        );
        let skills = Skills::from_save(&super::super::save::SaveFile::default());
        let mut known = KnownRecipes::seeded(book());
        assert!(!known.knows("copper_dagger"));

        // Walk the prerequisite chain to scrap using the quest API.
        let mut rng = super::super::rng::Rng::default();
        for id in ["welcome", "wolves", "trainer", "discipline", "scrap"] {
            quests.accept(id);
            let objs = quests.book.quest(id).unwrap().objective.clone();
            for o in objs {
                match o {
                    super::super::quests::Objective::Kill { entry, count, .. } => {
                        for _ in 0..count {
                            quests.on_kill(entry, &mut rng, &skills);
                        }
                    }
                    super::super::quests::Objective::Collect { from, count, .. } => {
                        for _ in 0..(count * 20) {
                            if quests.ready(quests.book.quest(id).unwrap(), &skills) {
                                break;
                            }
                            quests.on_kill(from[0], &mut rng, &skills);
                        }
                    }
                    super::super::quests::Objective::Use {
                        ability,
                        count,
                        min_targets,
                        ..
                    } => {
                        for _ in 0..count {
                            quests.on_ability(&ability, min_targets, &skills);
                        }
                    }
                    super::super::quests::Objective::Level { .. }
                    | super::super::quests::Objective::Deliver { .. }
                    | super::super::quests::Objective::Craft { .. } => {}
                }
            }
            assert!(quests.complete(id, &skills), "failed to complete {id}");
        }

        let newly_learned = known.sync_from_quests(&quests);
        assert_eq!(newly_learned, vec!["copper_dagger"]);
        assert!(known.knows("copper_dagger"));
    }

    #[test]
    fn consuming_a_full_reagent_stack_frees_space_for_output() {
        let b = book();
        let defs = test_defs();
        let smelt = b.recipe("smelt_copper").unwrap();
        let mut inv = Inventory::default();
        inv.add(&defs, 2770, 1).unwrap();
        for _ in 0..15 {
            inv.add(&defs, 99999, 1).unwrap();
        }
        let (ev, _) = execute_craft(b, smelt, true, 1, Some(StationKind::Forge), &mut inv, &defs)
            .expect("single ore frees its slot for the bar");
        assert_eq!(ev.output_entry, 2840);
        assert_eq!(pack_count(&inv, 2770), 0);
        assert_eq!(pack_count(&inv, 2840), 1);
    }

    #[test]
    fn full_2b_loop_mine_smelt_smith_equip_and_save() {
        let b = book();
        let mut defs = test_defs();
        defs.push(test_item(2901, "Mining Pick", 1));
        if let Some(dagger_def) = defs.iter_mut().find(|d| d.entry == 7166) {
            dagger_def.inventory_type = 13; // One-Hand weapon
        }
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        let mut inv = Inventory::default();
        inv.add(&defs, 2901, 1).unwrap();
        assert!(inv.has_item(2901), "hero carries a mining pick");

        // 1. Mine 6 Copper Ore (3 veins x 2 ore @ 17.5 XP/ore = exact 105 Mining XP -> Lv 2).
        for _ in 0..3 {
            inv.add(&defs, 2770, 2).unwrap();
            skills.add(Skill::Mining, 17.5 * 2.0);
        }
        assert_eq!(inv.count_of(2770), 6);
        assert_eq!(skills.xp(Skill::Mining), 105);
        assert_eq!(skills.level(Skill::Mining), 2);

        // 2. Smelt 6 Copper Ore -> 6 Copper Bars at the Forge (6 x 12.5 = 75 Mining XP -> 180 XP).
        let smelt = b.recipe("smelt_copper").unwrap();
        for _ in 0..6 {
            let (ev, _) = execute_craft(
                b,
                smelt,
                true,
                skills.level(Skill::Mining),
                Some(StationKind::Forge),
                &mut inv,
                &defs,
            )
            .expect("smelt succeeds at forge");
            skills.add(Skill::from_key(&ev.skill_key).unwrap(), ev.xp);
        }
        assert_eq!(inv.count_of(2770), 0);
        assert_eq!(inv.count_of(2840), 6);
        assert_eq!(skills.xp(Skill::Mining), 180);

        // 3. Learn copper_dagger and smith it at the Anvil (2 bars, +36 Blacksmithing XP).
        let mut known = KnownRecipes::seeded(b);
        assert!(known.learn("copper_dagger"));
        let dagger = b.recipe("copper_dagger").unwrap();
        let (ev, _) = execute_craft(
            b,
            dagger,
            known.knows("copper_dagger"),
            skills.level(Skill::Blacksmithing),
            Some(StationKind::Anvil),
            &mut inv,
            &defs,
        )
        .expect("smith succeeds at anvil");
        skills.add(Skill::from_key(&ev.skill_key).unwrap(), ev.xp);
        assert_eq!(inv.count_of(2840), 4);
        assert_eq!(inv.count_of(7166), 1);
        assert_eq!(skills.xp(Skill::Blacksmithing), 36);

        // 4. Equip the crafted Copper Dagger and verify save v5 snapshot preserves everything.
        let dagger_slot = inv
            .items()
            .find(|(slot, s)| *slot >= PACK_FIRST && s.entry == 7166)
            .map(|(slot, _)| slot)
            .unwrap();
        inv.auto_equip(&defs, dagger_slot, &skills)
            .expect("crafted dagger equips");
        assert!(inv.equipped().any(|(_, s)| s.entry == 7166));

        let quests = Quests::new(
            super::super::quests::Book::northshire(),
            &super::super::save::SaveFile::default(),
        );
        let belongings = Belongings::new(inv, "Smith".into(), 0);
        let snap = super::super::save::snapshot(
            &skills,
            super::super::skills::CombatStyle::default(),
            &quests,
            &belongings,
            &known.to_saved(),
        );
        assert_eq!(snap.version, super::super::save::CURRENT);
        assert!(snap.recipes.contains(&"copper_dagger".to_string()));
        assert_eq!(snap.xp.get("mining"), Some(&180.0));
        assert_eq!(snap.xp.get("blacksmithing"), Some(&36.0));
    }

    /// The bars the best known recipe eats from Blacksmithing 1 to `target` (by XP per bar among
    /// the recipes the level allows), and the XP left over at the end.
    fn bars_to_blacksmithing(target: u32, with_dagger: bool) -> (u32, u64) {
        let b = book();
        let mut known = KnownRecipes::seeded(b);
        if with_dagger {
            known.learn("copper_dagger");
        }
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        let mut bars = 0;
        while skills.level(Skill::Blacksmithing) < target {
            let level = skills.level(Skill::Blacksmithing);
            let best = b
                .recipe
                .iter()
                .filter(|r| r.skill == "blacksmithing" && known.knows(&r.key) && r.level <= level)
                .max_by(|x, y| {
                    let per_bar = |r: &RecipeDef| r.xp / r.inputs[0].count as f32;
                    per_bar(x).total_cmp(&per_bar(y))
                })
                .expect("a recipe is always open");
            bars += best.inputs[0].count;
            skills.add(Skill::Blacksmithing, best.xp);
        }
        (bars, skills.xp(Skill::Blacksmithing))
    }

    #[test]
    fn blacksmithing_5_is_about_two_dozen_bars_and_10_about_three_score() {
        // RuneScape's table: level 5 at 388 XP, level 10 at 1,154. The old book (6-bar daggers at
        // 25 XP, 6-bar maces at 40) took 96 bars to level 5 and 216 to level 10.
        for with_dagger in [false, true] {
            let (to5, xp5) = bars_to_blacksmithing(5, with_dagger);
            assert!((18..=26).contains(&to5), "{to5} bars to Blacksmithing 5");
            assert!(xp5 >= 388);
            let (to10, xp10) = bars_to_blacksmithing(10, with_dagger);
            assert!((55..=70).contains(&to10), "{to10} bars to Blacksmithing 10");
            assert!(xp10 >= 1154);
        }
    }

    #[test]
    fn bars_per_item_climb_by_tier_and_xp_per_bar_rises_with_them() {
        let b = book();
        let bars = |key: &str| b.recipe(key).unwrap().inputs[0].count;
        let per_bar = |key: &str| {
            let r = b.recipe(key).unwrap();
            r.xp / r.inputs[0].count as f32
        };
        assert_eq!(bars("flimsy_chain_bracers"), 1);
        assert_eq!(bars("rough_copper_vest"), 2);
        assert_eq!(bars("copper_dagger"), 2);
        assert_eq!(bars("copper_mace"), 3);
        assert_eq!(bars("copper_chain_vest"), 4);
        let ladder = [
            "flimsy_chain_bracers",
            "rough_copper_vest",
            "copper_mace",
            "copper_chain_vest",
        ];
        assert!(ladder.windows(2).all(|w| per_bar(w[0]) < per_bar(w[1])));
        // Something to smith from the first minute, with the starting recipes alone.
        assert!(b
            .recipe
            .iter()
            .any(|r| r.skill == "blacksmithing" && r.level == 1 && r.default_known));
    }

    #[test]
    fn apply_profession_xp_routes_veins_to_mining_and_herbs_to_herbalism() {
        use benilla_app::host::{
            CastEvent, CombatTextSpawn, PlaySeq, SpellGoTargets, SwingMessage,
        };
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.insert_resource(Skills::from_save(&super::super::save::SaveFile::default()));
        app.init_resource::<Chronicle>();
        app.init_resource::<Time<()>>();
        app.init_resource::<PlaySeq>();
        app.add_message::<CastEvent>();
        app.add_message::<SpellGoTargets>();
        app.add_message::<SwingMessage>();
        app.add_message::<CombatTextSpawn>();
        app.add_message::<GatherEvent>();
        app.add_message::<CraftEvent>();

        app.world_mut()
            .resource_mut::<Messages<GatherEvent>>()
            .write(GatherEvent {
                node_key: "copper_vein".into(),
                skill: "mining".into(),
                item_entry: 2770,
                count: 2,
                xp: 35.0,
            });
        app.world_mut()
            .resource_mut::<Messages<GatherEvent>>()
            .write(GatherEvent {
                node_key: "peacebloom".into(),
                skill: "herbalism".into(),
                item_entry: 2447,
                count: 1,
                xp: 12.5,
            });

        app.world_mut()
            .run_system_once(apply_profession_xp)
            .expect("apply_profession_xp runs");

        let skills = app.world().resource::<Skills>();
        assert_eq!(skills.xp_exact(Skill::Mining), 35.0);
        assert_eq!(skills.xp_exact(Skill::Herbalism), 12.5);
        assert_eq!(skills.xp_exact(Skill::Blacksmithing), 0.0);
        assert_eq!(skills.xp_exact(Skill::Alchemy), 0.0);
    }

    #[test]
    fn an_anvil_repair_spends_bars_and_trains_blacksmithing_through_the_panels_path() {
        use benilla_app::host::{
            CastEvent, CombatTextSpawn, PlaySeq, SpellGoTargets, SwingMessage,
        };
        use bevy::ecs::system::RunSystemOnce;

        fn repair_once(
            zone: Res<Zone>,
            skills: Res<Skills>,
            mut b: ResMut<Belongings>,
            mut chronicle: ResMut<Chronicle>,
            mut events: MessageWriter<CraftEvent>,
        ) {
            let done = repair_at_anvil(
                None,
                None,
                &zone,
                &skills,
                &mut b,
                &mut chronicle,
                &mut events,
                None,
            )
            .expect("the repair goes through");
            // Without the price tables every piece costs one bar.
            assert_eq!(done.bars, 1);
        }

        let mut defs = test_defs();
        let mut sword = test_item(25, "Worn Shortsword", 1);
        sword.class = 2;
        sword.subclass = 7;
        sword.inventory_type = 21;
        sword.item_level = 1;
        sword.max_durability = 20;
        defs.push(sword);
        let zone = Zone(crate::data::ZoneFile {
            name: "Test".into(),
            map: 0,
            start: [0.0; 3],
            creature: Vec::new(),
            spawn: Vec::new(),
            npc: Vec::new(),
            item: defs.clone(),
            loot: Vec::new(),
            vendor: Vec::new(),
            gameobject: Vec::new(),
            go_spawn: Vec::new(),
        });
        let mut inv = Inventory::default();
        inv.place(crate::inventory::MAIN_HAND, 25, 1).unwrap();
        inv.add(&defs, 2840, 5).unwrap();
        inv.wear(&defs, 0.10);
        assert!(inv.get(crate::inventory::MAIN_HAND).unwrap().lost > 0);

        let mut app = App::new();
        app.insert_resource(zone);
        app.insert_resource(Belongings::new(inv, "Smith".into(), 7));
        // Blacksmithing 2 (a level 1 weapon asks 2): 100 of the 83 XP level 2 takes.
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        skills.add(Skill::Blacksmithing, 100.0);
        assert_eq!(skills.level(Skill::Blacksmithing), 2);
        app.insert_resource(skills);
        app.init_resource::<Chronicle>();
        app.init_resource::<Time<()>>();
        app.init_resource::<PlaySeq>();
        app.add_message::<CastEvent>();
        app.add_message::<SpellGoTargets>();
        app.add_message::<SwingMessage>();
        app.add_message::<CombatTextSpawn>();
        app.add_message::<GatherEvent>();
        app.add_message::<CraftEvent>();

        app.world_mut().run_system_once(repair_once).unwrap();
        app.world_mut()
            .run_system_once(apply_profession_xp)
            .unwrap();

        let rules = durability::rules();
        let skills = app.world().resource::<Skills>();
        assert_eq!(
            skills.xp_exact(Skill::Blacksmithing),
            100.0 + f64::from(rules.xp(1))
        );
        let b = app.world().resource::<Belongings>();
        // One bar spent, the sword whole, the purse as it was.
        assert_eq!(b.inv.count_of(2840), 4);
        assert_eq!(b.inv.get(crate::inventory::MAIN_HAND).unwrap().lost, 0);
        assert_eq!(b.money, 7);
    }

    #[test]
    fn alchemy_recipes_load_with_vanilla_reagents_and_no_station() {
        let b = book();
        type ExpectedRecipe<'a> = (&'a str, &'a [(&'a str, u32)], &'a str);
        let expected: [ExpectedRecipe<'_>; 3] = [
            (
                "minor_healing_potion",
                &[("peacebloom", 1), ("silverleaf", 1), ("empty_vial", 1)],
                "minor_healing_potion",
            ),
            (
                "elixir_of_lions_strength",
                &[("earthroot", 1), ("silverleaf", 1), ("empty_vial", 1)],
                "elixir_of_lions_strength",
            ),
            (
                "elixir_of_minor_defense",
                &[("silverleaf", 2), ("empty_vial", 1)],
                "elixir_of_minor_defense",
            ),
        ];
        for (key, reagents, output) in expected {
            let r = b.recipe(key).unwrap_or_else(|| panic!("missing {key}"));
            assert_eq!(r.skill, "alchemy");
            assert_eq!(r.level, 1);
            assert_eq!(r.station, None, "{key} needs no station");
            assert!(r.default_known, "{key} known from the start");
            let got: Vec<(&str, u32)> = r
                .inputs
                .iter()
                .map(|i| (i.item.as_str(), i.count))
                .collect();
            assert_eq!(got, reagents, "{key} reagents");
            assert_eq!(r.output.item, output);
            assert_eq!(r.output.count, 1);
            assert!(r.xp > 0.0);
        }
        // Earthroot brew scales higher in XP than the starter Peacebloom/Silverleaf potion.
        let heal = b.recipe("minor_healing_potion").unwrap();
        let lion = b.recipe("elixir_of_lions_strength").unwrap();
        assert!(lion.xp > heal.xp);
        assert_eq!(b.recipes_at(None).len(), 3);
    }

    #[test]
    fn stationless_recipe_crafts_anywhere_and_stationed_still_needs_its_station() {
        let b = book();
        let defs = test_defs();
        let potion = b.recipe("minor_healing_potion").unwrap();
        let smelt = b.recipe("smelt_copper").unwrap();
        let vest = b.recipe("rough_copper_vest").unwrap();

        // Station-less Alchemy crafts with no station, or while standing near a Forge or Anvil.
        for here in [None, Some(StationKind::Forge), Some(StationKind::Anvil)] {
            let mut inv = Inventory::default();
            inv.add(&defs, 2447, 1).unwrap(); // Peacebloom
            inv.add(&defs, 765, 1).unwrap(); // Silverleaf
            inv.add(&defs, 3371, 1).unwrap(); // Empty Vial
            let (ev, _) = execute_craft(b, potion, true, 1, here, &mut inv, &defs)
                .unwrap_or_else(|e| panic!("potion failed at {here:?}: {e:?}"));
            assert_eq!(ev.recipe_key, "minor_healing_potion");
            assert_eq!(ev.skill_key, "alchemy");
            assert_eq!(pack_count(&inv, 118), 1);
        }

        // Stationed recipes still refuse away from their station (and at the wrong station).
        let mut ore_inv = Inventory::default();
        ore_inv.add(&defs, 2770, 2).unwrap();
        assert_eq!(
            execute_craft(b, smelt, true, 1, None, &mut ore_inv, &defs),
            Err(CraftRefusal::WrongStation {
                required: StationKind::Forge,
                current: None,
            })
        );
        assert_eq!(pack_count(&ore_inv, 2770), 2);

        let mut bar_inv = Inventory::default();
        bar_inv.add(&defs, 2840, 2).unwrap();
        assert_eq!(
            execute_craft(b, vest, true, 1, None, &mut bar_inv, &defs),
            Err(CraftRefusal::WrongStation {
                required: StationKind::Anvil,
                current: None,
            })
        );
        assert_eq!(
            execute_craft(
                b,
                vest,
                true,
                1,
                Some(StationKind::Forge),
                &mut bar_inv,
                &defs
            ),
            Err(CraftRefusal::WrongStation {
                required: StationKind::Anvil,
                current: Some(StationKind::Forge),
            })
        );
        assert_eq!(pack_count(&bar_inv, 2840), 2);

        // Panel tabs show only what is usable where the hero stands.
        let away = usable_tabs(|_| false);
        assert_eq!(away, vec![None]);
        assert_eq!(active_tab(Some(StationKind::Forge), &away), None);
        let at_forge = usable_tabs(|st| st == StationKind::Forge);
        assert_eq!(at_forge, vec![Some(StationKind::Forge), None]);
        assert_eq!(
            active_tab(Some(StationKind::Forge), &at_forge),
            Some(StationKind::Forge)
        );
        assert_eq!(active_tab(Some(StationKind::Anvil), &at_forge), None);
    }

    #[test]
    fn brewing_consumes_reagents_and_yields_usable_potion_and_elixirs() {
        use crate::combat::HeroState;
        use crate::consume::{self, ConsumeCooldowns, UseOutcome};
        use crate::effects::Effect;
        use crate::inventory::BAG_PLAYER;
        use crate::rng::Rng;

        let b = book();
        let defs = test_defs();
        let zone = Zone(crate::data::ZoneFile {
            name: "Test".into(),
            map: 0,
            start: [0.0; 3],
            creature: Vec::new(),
            spawn: Vec::new(),
            npc: Vec::new(),
            item: defs.clone(),
            loot: Vec::new(),
            vendor: Vec::new(),
            gameobject: Vec::new(),
            go_spawn: Vec::new(),
        });

        let mut inv = Inventory::default();
        inv.add(&defs, 2447, 1).unwrap(); // Peacebloom
        inv.add(&defs, 765, 4).unwrap(); // Silverleaf (1 + 1 + 2)
        inv.add(&defs, 2449, 1).unwrap(); // Earthroot
        inv.add(&defs, 3371, 3).unwrap(); // Empty Vials

        // Brew all three alchemy recipes with no station.
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        for key in [
            "minor_healing_potion",
            "elixir_of_lions_strength",
            "elixir_of_minor_defense",
        ] {
            let recipe = b.recipe(key).unwrap();
            let (ev, _) = execute_craft(
                b,
                recipe,
                true,
                skills.level(Skill::Alchemy),
                None,
                &mut inv,
                &defs,
            )
            .unwrap_or_else(|e| panic!("brew {key} failed: {e:?}"));
            skills.add(Skill::from_key(&ev.skill_key).unwrap(), ev.xp);
        }

        // All reagents consumed, one of each brew in the backpack, Alchemy XP awarded.
        assert_eq!(pack_count(&inv, 2447), 0);
        assert_eq!(pack_count(&inv, 765), 0);
        assert_eq!(pack_count(&inv, 2449), 0);
        assert_eq!(pack_count(&inv, 3371), 0);
        assert_eq!(pack_count(&inv, 118), 1);
        assert_eq!(pack_count(&inv, 2454), 1);
        assert_eq!(pack_count(&inv, 5997), 1);
        assert!(skills.xp(Skill::Alchemy) > 0);

        // Each brewed item is genuinely usable through `consume::use_slot`.
        let mut belongings = Belongings::new(inv, "Alchemist".into(), 0);
        let mut hero = HeroState::default();
        hero.max_hp = 200.0;
        hero.hp = 60.0;
        let mut cooldowns = ConsumeCooldowns::default();
        let mut rng = Rng::seeded(42);

        let heal_slot = consume::find_ready_heal_slot(&belongings.inv, &cooldowns)
            .expect("brewed healing potion is ready to drink");
        let outcome = consume::use_slot(
            consume::book(),
            &zone,
            BAG_PLAYER,
            heal_slot,
            false,
            &mut belongings,
            &mut hero,
            &mut cooldowns,
            &mut rng,
        )
        .expect("brewed healing potion drinks cleanly");
        assert!(
            matches!(outcome, UseOutcome::Healed { healed, .. } if (70.0..=90.0).contains(&healed))
        );
        assert_eq!(pack_count(&belongings.inv, 118), 0);

        for (entry, expected_buff) in [(2454, Effect::Might), (5997, Effect::Fortified)] {
            let slot = belongings
                .inv
                .items()
                .find(|(s, st)| *s >= PACK_FIRST && st.entry == entry)
                .map(|(s, _)| s)
                .expect("brewed elixir in pack");
            let out = consume::use_slot(
                consume::book(),
                &zone,
                BAG_PLAYER,
                slot,
                false,
                &mut belongings,
                &mut hero,
                &mut cooldowns,
                &mut rng,
            )
            .expect("brewed elixir drinks cleanly");
            assert!(matches!(out, UseOutcome::Buffed { buff, .. } if buff == expected_buff));
            assert!(hero.effects.has(expected_buff));
            assert_eq!(pack_count(&belongings.inv, entry), 0);
        }
    }
}
