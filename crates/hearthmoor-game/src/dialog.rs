//! Talking: the window a person opens (their greeting and the quests they offer or take back),
//! accepting and handing in, and the quest tracker that lists what the hero is doing.

use bevy::prelude::*;

use super::data::Zone;
use super::hero::Hero;
use super::npcs::{name_of, Npc};
use super::quests::{QuestDef, Quests};
use super::skills::{Skill, Skills};
use super::sounds;
use super::ui::{panel, rgb, text, Chronicle, DIM, GOLD, TEXT};
use super::units::{self, flat, Fx};

/// How far the hero may wander before the window closes, yards.
const WALK_AWAY: f32 = 8.0;
const GREEN: u32 = 0x7CDB6A;
const HEADER: u32 = 0xD9B464;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Page {
    /// The greeting and a list of quests.
    Menu,
    Offer(String),
    Progress(String),
    Complete(String),
}

pub(super) struct Open {
    pub(super) npc: Entity,
    pub(super) entry: u32,
    pub(super) name: String,
    pub(super) page: Page,
}

#[derive(Resource, Default)]
pub(super) struct Dialog {
    pub(super) open: Option<Open>,
    /// A person whose goods the hero asked to see, for [`super::vendor`] to open.
    pub(super) trade: Option<Entity>,
    /// Bumped on every change, for the view.
    rev: u32,
}

impl Dialog {
    /// Opens at `npc`: straight onto the one thing they have, else the list.
    pub(super) fn open(
        &mut self,
        npc: Entity,
        entry: u32,
        name: &str,
        quests: &Quests,
        skills: &Skills,
    ) {
        self.open = Some(Open {
            npc,
            entry,
            name: name.to_string(),
            page: first_page(quests, skills, entry),
        });
        self.rev += 1;
    }

    pub(super) fn close(&mut self) {
        if self.open.take().is_some() {
            self.rev += 1;
        }
    }

    fn show(&mut self, page: Page) {
        if let Some(o) = self.open.as_mut() {
            o.page = page;
            self.rev += 1;
        }
    }
}

/// What a person has for the hero, in the order the list shows it.
pub(super) fn options(quests: &Quests, skills: &Skills, entry: u32) -> Vec<Page> {
    let mut out = Vec::new();
    let turn_ins = quests.turn_ins_at(entry);
    for q in &turn_ins {
        if quests.ready(q, skills) {
            out.push(Page::Complete(q.id.clone()));
        }
    }
    for q in quests.offers_at(entry) {
        out.push(Page::Offer(q.id.clone()));
    }
    for q in &turn_ins {
        if !quests.ready(q, skills) {
            out.push(Page::Progress(q.id.clone()));
        }
    }
    out
}

fn first_page(quests: &Quests, skills: &Skills, entry: u32) -> Page {
    let opts = options(quests, skills, entry);
    if opts.len() == 1 {
        opts[0].clone()
    } else {
        Page::Menu
    }
}

/// A button in the window.
#[derive(Component, Clone)]
pub(super) enum Action {
    Show(Page),
    Accept(String),
    Complete(String),
    /// "Let me browse your goods": the stock merchant window.
    Trade,
    Close,
}

#[derive(Component)]
pub(super) struct DialogRoot;
#[derive(Component)]
pub(super) struct TrackerRoot;

pub(super) fn setup(mut commands: Commands) {
    commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(280.0),
            top: Val::Px(96.0),
            width: Val::Px(460.0),
            padding: UiRect::all(Val::Px(16.0)),
            row_gap: Val::Px(8.0),
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        }),
        GlobalZIndex(400),
        DialogRoot,
    ));
    commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(14.0),
            width: Val::Px(330.0),
            padding: UiRect::all(Val::Px(12.0)),
            row_gap: Val::Px(4.0),
            flex_direction: FlexDirection::Column,
            ..default()
        }),
        GlobalZIndex(300),
        TrackerRoot,
    ));
}

fn font(assets: &AssetServer) -> Handle<Font> {
    assets.load("mpq://Fonts/FRIZQT__.TTF")
}

fn button(f: &Handle<Font>, label: &str, action: Action, primary: bool) -> impl Bundle {
    (
        Button,
        Node {
            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(rgb(if primary { 0x4A3214 } else { 0x261A10 })),
        BorderColor::all(rgb(if primary { GOLD } else { 0x8A6A3A })),
        action,
        children![text(
            f,
            label.to_string(),
            15.0,
            if primary { GOLD } else { TEXT }
        )],
    )
}

fn objectives_block(
    p: &mut ChildSpawnerCommands,
    f: &Handle<Font>,
    quests: &Quests,
    skills: &Skills,
    q: &QuestDef,
    counts: bool,
) {
    if q.objective.is_empty() {
        return;
    }
    p.spawn(text(f, "Objectives", 15.0, HEADER));
    for (i, o) in q.objective.iter().enumerate() {
        let have = if counts { quests.have(q, i, skills) } else { 0 };
        let met = counts && have >= o.need();
        let line = if counts { o.describe(have) } else { o.goal() };
        p.spawn(text(
            f,
            format!("•  {line}"),
            14.0,
            if met { GREEN } else { TEXT },
        ));
    }
}

fn rewards_block(p: &mut ChildSpawnerCommands, f: &Handle<Font>, q: &QuestDef, zone: &Zone) {
    let lines = q.reward.describe(|e| {
        zone.item(e)
            .map_or_else(|| format!("item {e}"), |d| d.name.clone())
    });
    if lines.is_empty() {
        return;
    }
    p.spawn(text(f, "Rewards", 15.0, HEADER));
    for l in lines {
        p.spawn(text(f, format!("•  {l}"), 14.0, GOLD));
    }
}

fn row(p: &mut ChildSpawnerCommands, build: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn(Node {
        column_gap: Val::Px(10.0),
        margin: UiRect::top(Val::Px(6.0)),
        ..default()
    })
    .with_children(build);
}

/// Rebuilds the window when it changed.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_dialog(
    mut commands: Commands,
    assets: Res<AssetServer>,
    zone: Res<Zone>,
    dialog: Res<Dialog>,
    quests: Res<Quests>,
    skills: Res<Skills>,
    npcs: Query<&Npc>,
    mut shown: Local<u32>,
    mut root: Query<(Entity, &mut Node), With<DialogRoot>>,
) {
    if *shown == dialog.rev {
        return;
    }
    *shown = dialog.rev;
    let Ok((root, mut node)) = root.single_mut() else {
        return;
    };
    commands.entity(root).despawn_related::<Children>();
    let Some(open) = &dialog.open else {
        node.display = Display::None;
        return;
    };
    node.display = Display::Flex;
    let f = font(&assets);
    let subname = npcs
        .get(open.npc)
        .map(|n| n.subname.clone())
        .unwrap_or_default();
    commands.entity(root).with_children(|p| {
        p.spawn(text(&f, open.name.clone(), 20.0, GOLD));
        if !subname.is_empty() {
            p.spawn(text(&f, format!("<{subname}>"), 13.0, DIM));
        }
        match &open.page {
            Page::Menu => {
                let greeting = quests
                    .book
                    .greeting(open.entry)
                    .unwrap_or("Well met, traveller.");
                p.spawn(text(&f, greeting.to_string(), 15.0, TEXT));
                for page in options(&quests, &skills, open.entry) {
                    let (mark, color, id) = match &page {
                        Page::Complete(id) => ("?", GOLD, id),
                        Page::Offer(id) => ("!", GOLD, id),
                        Page::Progress(id) => ("?", 0x9A9A9A, id),
                        Page::Menu => continue,
                    };
                    let Some(q) = quests.book.quest(id) else {
                        continue;
                    };
                    p.spawn((
                        Button,
                        Node {
                            column_gap: Val::Px(8.0),
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                            ..default()
                        },
                        Action::Show(page.clone()),
                        children![
                            text(&f, mark, 17.0, color),
                            text(&f, q.title.clone(), 15.0, GOLD),
                        ],
                    ));
                }
                if zone.vendor(open.entry).is_some() {
                    p.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                            ..default()
                        },
                        Action::Trade,
                        children![text(&f, "Let me browse your goods.", 15.0, GOLD)],
                    ));
                }
                row(p, |r| {
                    r.spawn(button(&f, "Goodbye", Action::Close, false));
                });
            }
            Page::Offer(id) => {
                let Some(q) = quests.book.quest(id) else {
                    return;
                };
                p.spawn(text(&f, q.title.clone(), 18.0, GOLD));
                p.spawn(text(
                    &f,
                    format!("Recommended combat level {}", q.level),
                    12.0,
                    DIM,
                ));
                p.spawn(text(&f, q.text.clone(), 15.0, TEXT));
                objectives_block(p, &f, &quests, &skills, q, false);
                rewards_block(p, &f, q, &zone);
                row(p, |r| {
                    r.spawn(button(&f, "Accept", Action::Accept(id.clone()), true));
                    r.spawn(button(&f, "Decline", Action::Close, false));
                });
            }
            Page::Progress(id) => {
                let Some(q) = quests.book.quest(id) else {
                    return;
                };
                p.spawn(text(&f, q.title.clone(), 18.0, GOLD));
                p.spawn(text(&f, q.progress.clone(), 15.0, TEXT));
                objectives_block(p, &f, &quests, &skills, q, true);
                row(p, |r| {
                    r.spawn(button(&f, "Goodbye", Action::Close, false));
                });
            }
            Page::Complete(id) => {
                let Some(q) = quests.book.quest(id) else {
                    return;
                };
                p.spawn(text(&f, q.title.clone(), 18.0, GOLD));
                p.spawn(text(&f, q.complete.clone(), 15.0, TEXT));
                rewards_block(p, &f, q, &zone);
                row(p, |r| {
                    r.spawn(button(
                        &f,
                        "Complete Quest",
                        Action::Complete(id.clone()),
                        true,
                    ));
                });
            }
        }
    });
}

/// Pays a quest's XP reward. Its items come from [`super::realm`], and any ability it teaches
/// unlocks and announces itself once in [`super::combat::sync_unlocks`].
fn pay(
    q: &QuestDef,
    skills: &mut Skills,
    fx: &mut Fx,
    chronicle: &mut Chronicle,
    hero: Option<Entity>,
) {
    for s in Skill::ALL {
        let Some(&xp) = q.reward.xp.get(s.key()) else {
            continue;
        };
        if let Some((_, level)) = skills.add(s, xp as f32) {
            if let Some(h) = hero {
                fx.word(h, format!("{} {level}!", s.name()), units::COLOR_LEVEL);
            }
            chronicle.say(format!("{} reached level {level}!", s.name()), 0xF2CF6B);
            chronicle.cue(sounds::LEVEL_UP);
        }
    }
}

/// The window's buttons, and closing it when the hero walks off.
#[allow(clippy::too_many_arguments)]
pub(super) fn dialog_actions(
    actions: Query<(&Interaction, &Action), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    zone: Res<Zone>,
    mut dialog: ResMut<Dialog>,
    mut quests: ResMut<Quests>,
    mut skills: ResMut<Skills>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    hero: Query<(Entity, &Transform), With<Hero>>,
    npcs: Query<&Transform, With<Npc>>,
) {
    let Some(open) = &dialog.open else {
        return;
    };
    let me = hero.single().ok();
    let gone = match (me, npcs.get(open.npc)) {
        (Some((_, h)), Ok(n)) => flat(h.translation - n.translation).length() > WALK_AWAY,
        _ => true,
    };
    if gone || keys.just_pressed(KeyCode::Escape) {
        chronicle.cue(sounds::TALK_CLOSE);
        dialog.close();
        return;
    }
    let pressed = actions
        .iter()
        .find(|(i, _)| **i == Interaction::Pressed)
        .map(|(_, a)| a.clone());
    let Some(action) = pressed else { return };
    run(
        action,
        &zone,
        &mut dialog,
        &mut quests,
        &mut skills,
        &mut fx,
        &mut chronicle,
        me.map(|(e, _)| e),
    );
}

/// Does what a button says; the dev bot presses them through here too.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    action: Action,
    zone: &Zone,
    dialog: &mut Dialog,
    quests: &mut Quests,
    skills: &mut Skills,
    fx: &mut Fx,
    chronicle: &mut Chronicle,
    hero: Option<Entity>,
) {
    let Some(entry) = dialog.open.as_ref().map(|o| o.entry) else {
        return;
    };
    match action {
        Action::Show(page) => dialog.show(page),
        Action::Trade => {
            dialog.trade = dialog.open.as_ref().map(|o| o.npc);
            dialog.close();
        }
        Action::Close => {
            chronicle.cue(sounds::TALK_CLOSE);
            dialog.close();
        }
        Action::Accept(id) => {
            if quests.accept(&id) {
                if let Some(q) = quests.book.quest(&id) {
                    chronicle.cue(sounds::QUEST_ACCEPT);
                    chronicle.say(format!("Quest accepted: {}", q.title), 0xF2CF6B);
                    if q.objective.is_empty() && q.ender != entry {
                        chronicle.say(
                            format!("Find {} to hand it in.", name_of(zone, q.ender)),
                            0xC8BEA8,
                        );
                    } else if !q.hint.is_empty() {
                        chronicle.say(q.hint.clone(), 0xC8BEA8);
                    }
                }
            }
            dialog.close();
        }
        Action::Complete(id) => {
            let wants = quests
                .book
                .quest(&id)
                .map_or(0, |q| q.reward.items.len() as u32);
            if wants > quests.pack_room {
                chronicle.say(
                    "Your pack is full. Make room (drag an item out of your bags to destroy it), then hand this in.",
                    0xFF6A5A,
                );
                return;
            }
            if quests.complete(&id, skills) {
                if let Some(q) = quests.book.quest(&id) {
                    chronicle.cue(sounds::QUEST_COMPLETE);
                    chronicle.say(format!("Quest complete: {}", q.title), 0x7CDB6A);
                    if let Some(h) = hero {
                        fx.word(h, "Quest complete!".into(), 0xFF7C_DB6A);
                    }
                    pay(q, skills, fx, chronicle, hero);
                }
                if quests.all_done() {
                    chronicle.say(quests.book.zone_done.clone(), 0xF2CF6B);
                }
            }
            // On to whatever this person has next.
            match options(quests, skills, entry).first() {
                Some(_) => {
                    let next = first_page(quests, skills, entry);
                    dialog.show(next);
                }
                None => dialog.close(),
            }
        }
    }
}

/// Lists the quests under way, what each still needs, and where to hand them in.
pub(super) fn draw_tracker(
    mut commands: Commands,
    assets: Res<AssetServer>,
    zone: Res<Zone>,
    quests: Res<Quests>,
    skills: Res<Skills>,
    mut shown: Local<(u32, u32)>,
    root: Query<Entity, With<TrackerRoot>>,
) {
    // Level goals move with the skills; everything else with the quests.
    let skill_rev = Skill::ALL.iter().map(|s| skills.level(*s)).sum::<u32>();
    if *shown == (quests.rev, skill_rev) {
        return;
    }
    *shown = (quests.rev, skill_rev);
    let Ok(root) = root.single() else { return };
    commands.entity(root).despawn_related::<Children>();
    let f = font(&assets);
    commands.entity(root).with_children(|p| {
        p.spawn(text(&f, "QUESTS", 18.0, GOLD));
        let mut any = false;
        for q in quests.active() {
            any = true;
            let ready = quests.ready(q, &skills);
            p.spawn(text(
                &f,
                if ready {
                    format!("{}  (Complete)", q.title)
                } else {
                    q.title.clone()
                },
                15.0,
                if ready { GREEN } else { GOLD },
            ))
            .insert(Node {
                margin: UiRect::top(Val::Px(4.0)),
                ..default()
            });
            if ready {
                p.spawn(text(
                    &f,
                    format!("Return to {}", name_of(&zone, q.ender)),
                    13.0,
                    TEXT,
                ));
                continue;
            }
            for (i, o) in q.objective.iter().enumerate() {
                let have = quests.have(q, i, &skills);
                p.spawn(text(
                    &f,
                    format!("•  {}", o.describe(have)),
                    13.0,
                    if have >= o.need() { GREEN } else { TEXT },
                ));
            }
            if !q.hint.is_empty() {
                p.spawn(text(&f, q.hint.clone(), 12.0, DIM));
            }
        }
        if !any {
            let line = if quests.all_done() {
                quests.book.zone_done.clone()
            } else {
                "Look for a gold ! over someone's head.".to_string()
            };
            p.spawn(text(&f, line, 13.0, DIM));
        }
    });
}

/// Progress from the fight, the drops it yields, and the skill levels, told as it happens.
#[allow(clippy::too_many_arguments)]
pub(super) fn track(
    mut kills: MessageReader<super::quests::Killed>,
    mut uses: MessageReader<super::quests::AbilityLanded>,
    mut crafts: MessageReader<super::craft::CraftEvent>,
    belongings: Res<super::realm::Belongings>,
    mut rng: ResMut<super::rng::Rng>,
    zone: Res<Zone>,
    mut quests: ResMut<Quests>,
    skills: Res<Skills>,
    mut last_levels: Local<Option<[u32; Skill::ALL.len()]>>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    hero: Query<Entity, With<Hero>>,
) {
    let mut notes = Vec::new();
    for k in kills.read() {
        notes.extend(quests.on_kill(k.entry, &mut rng, &skills));
    }
    for u in uses.read() {
        notes.extend(quests.on_ability(&u.ability, u.targets, &skills));
    }
    for c in crafts.read() {
        notes.extend(quests.on_craft(&c.recipe_key, &skills));
    }
    notes.extend(quests.on_pack(|e| super::craft::pack_count(&belongings.inv, e), &skills));
    let levels = Skill::ALL.map(|s| skills.level(s));
    if let Some(before) = *last_levels {
        for (i, s) in Skill::ALL.iter().enumerate() {
            if levels[i] > before[i] {
                notes.extend(quests.on_level(*s, &skills));
            }
        }
    }
    *last_levels = Some(levels);
    let hero = hero.single().ok();
    for n in notes {
        match n {
            super::quests::Note::Progress { text, item } => {
                if let Some(h) = hero {
                    let shown = if item {
                        format!("+ {text}")
                    } else {
                        text.clone()
                    };
                    fx.word(h, shown, 0xFFF2_E6C8);
                }
                if item {
                    chronicle.cue(sounds::LOOT);
                    chronicle.say(format!("Looted: {text}"), 0xC8BEA8);
                }
            }
            super::quests::Note::Ready { id } => {
                chronicle.cue(sounds::QUEST_READY);
                if let Some(q) = quests.book.quest(&id) {
                    chronicle.say(
                        format!("{}: done! Return to {}.", q.title, name_of(&zone, q.ender)),
                        0x7CDB6A,
                    );
                }
            }
        }
    }
}
