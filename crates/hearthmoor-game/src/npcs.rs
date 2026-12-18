//! The zone's people: friendly units from the zone file, a floating name over each with the quest
//! marker (a gold `!` for work on offer, a gold `?` for work to hand in), and walking over to talk.

use std::collections::HashSet;

use benilla_world::view::WorldCamera;
use benilla_world::world_point::WorldPoint;
use bevy::prelude::*;

use super::data::Zone;
use super::dialog::Dialog;
use super::hero::Hero;
use super::quests::Quests;
use super::skills::Skills;
use super::ui::{rgb, Blocks, Chronicle};
use super::units::{self, flat, wow_to_bevy, UnitSpec, Weapon};

/// How near the hero must stand to talk, yards.
pub(super) const TALK_RANGE: f32 = 4.0;
/// Guid serials for people, apart from the hero's and the creatures'.
const SERIAL_BASE: u64 = 0x4000_0000;
/// How far a name shows: quest people further, so the way to them is clear.
const NAME_RANGE: f32 = 32.0;
const QUEST_NAME_RANGE: f32 = 110.0;
/// Seconds after spawning during which an indoor bystander is cleared away: the camera, above
/// the roofs, could never see them.
const INDOOR_CHECK_S: f32 = 20.0;

const NAME: u32 = 0x7CDB6A;
const SUBNAME: u32 = 0xB9C7A8;
const MARK: u32 = 0xF2CF6B;
const MARK_PENDING: u32 = 0x9A9A9A;

#[derive(Component)]
pub(super) struct Npc {
    pub(super) entry: u32,
    pub(super) name: String,
    pub(super) subname: String,
    /// Named by a quest: never cleared away, and named from further off.
    pub(super) quest: bool,
    /// Stands where the quest content placed them, on the terrain.
    snap: bool,
    age: f32,
}

/// The person the hero is walking over to talk to.
#[derive(Resource, Default)]
pub(super) struct TalkOrder(pub(super) Option<Entity>);

/// The floating name over a person.
#[derive(Component)]
pub(super) struct NpcLabel(Entity);
#[derive(Component)]
pub(super) struct LabelMark;
#[derive(Component)]
pub(super) struct LabelName;
#[derive(Component)]
pub(super) struct LabelSub;

/// The quest marker over `entry`: `?` gold for a hand-in, `!` gold for an offer, `?` grey for
/// work under way.
pub(super) fn marker(quests: &Quests, skills: &Skills, entry: u32) -> Option<(&'static str, u32)> {
    let turn_ins = quests.turn_ins_at(entry);
    if turn_ins.iter().any(|q| quests.ready(q, skills)) {
        Some(("?", MARK))
    } else if !quests.offers_at(entry).is_empty() {
        Some(("!", MARK))
    } else if !turn_ins.is_empty() {
        Some(("?", MARK_PENDING))
    } else {
        None
    }
}

/// A person's name by entry, for the quest texts.
pub(super) fn name_of(zone: &Zone, entry: u32) -> String {
    zone.0
        .npc
        .iter()
        .find(|n| n.entry == entry)
        .map_or_else(|| format!("#{entry}"), |n| n.name.clone())
}

/// Places everyone once, the first frame the world is in.
pub(super) fn spawn_npcs(
    mut done: Local<bool>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    zone: Res<Zone>,
    quests: Res<Quests>,
    mut chronicle: ResMut<Chronicle>,
) {
    if *done {
        return;
    }
    *done = true;
    let font: Handle<Font> = assets.load("mpq://Fonts/FRIZQT__.TTF");
    let quest_npcs: HashSet<u32> = quests.book.quest_npcs().collect();
    let mut placed = HashSet::new();
    for (i, n) in zone.0.npc.iter().enumerate() {
        let place = quests.book.npc_place.iter().find(|p| p.entry == n.entry);
        // A quest person moved by the content appears once, at the new spot.
        if place.is_some() && !placed.insert(n.entry) {
            continue;
        }
        let (pos, facing) = place.map_or((n.pos, n.facing), |p| (p.pos, p.facing));
        let weapons: Vec<Weapon> = n
            .weapons
            .iter()
            .map(|w| {
                (
                    w[0] as u16,
                    w[1],
                    w[2] as u8,
                    w[3] as u8,
                    w[4] as u8,
                    w[5] as u8,
                    w[6] as u8,
                )
            })
            .collect();
        let e = units::spawn_unit(
            &mut commands,
            &UnitSpec {
                serial: SERIAL_BASE + i as u64,
                display: n.display,
                scale: if n.scale > 0.0 { n.scale } else { 1.0 },
                level: 10,
                faction: units::FACTION_FRIENDLY,
                bytes0: 0,
                weapons: &weapons,
                sheath: 0,
                health: 100,
                npc_flags: zone.vendor(n.entry).map_or(0, |v| {
                    units::NPC_FLAG_VENDOR | if v.repair { units::NPC_FLAG_REPAIR } else { 0 }
                }),
            },
            wow_to_bevy(pos),
            facing,
        );
        let quest = quest_npcs.contains(&n.entry);
        commands.entity(e).insert(Npc {
            entry: n.entry,
            name: n.name.clone(),
            subname: n.subname.clone(),
            quest,
            snap: place.is_some(),
            age: 0.0,
        });
        spawn_label(&mut commands, &font, e, n, quest);
    }
    for entry in &quest_npcs {
        if !zone.0.npc.iter().any(|n| n.entry == *entry) {
            error!("hearthmoor: quest person {entry} is not in the zone file; re-run the export");
        }
    }
    if zone.0.npc.is_empty() {
        chronicle.say(
            "Nobody lives here: the zone file has no people. Re-run scripts/hearthmoor-export.ps1.",
            0xFF6A5A,
        );
    } else {
        chronicle.say(
            "Look for a gold ! over someone's head: they have work for you.",
            0xF2CF6B,
        );
    }
}

fn label_text(font: &Handle<Font>, size: f32, color: u32) -> impl Bundle {
    (
        Text::new(""),
        TextFont {
            font: font.clone(),
            font_size: size,
            ..default()
        },
        TextColor(rgb(color)),
        TextShadow {
            offset: Vec2::splat(1.5),
            color: Color::BLACK,
        },
        TextLayout::new_with_justify(Justify::Center),
    )
}

fn spawn_label(
    commands: &mut Commands,
    font: &Handle<Font>,
    npc: Entity,
    def: &super::data::NpcDef,
    quest: bool,
) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(LABEL_W),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(200),
            NpcLabel(npc),
            // A click on the name talks, like a click on the person.
            Button,
            Blocks,
        ))
        .with_children(|l| {
            l.spawn((label_text(font, 46.0, MARK), LabelMark));
            l.spawn((
                label_text(font, if quest { 15.0 } else { 13.0 }, NAME),
                LabelName,
            ))
            .insert(Text::new(def.name.clone()));
            let sub = if def.subname.is_empty() {
                String::new()
            } else {
                format!("<{}>", def.subname)
            };
            l.spawn((label_text(font, 12.0, SUBNAME), LabelSub))
                .insert(Text::new(sub));
        });
}

const LABEL_W: f32 = 260.0;
/// Label height above the marker's baseline, pixels: the marker sits just over the head.
const LABEL_H: f32 = 84.0;
/// Head height for a scale-1 body, yards.
const HEAD: f32 = 2.5;

/// Moves every name over its person's head, sets the marker, and hides what is far or behind.
pub(super) fn place_labels(
    quests: Res<Quests>,
    skills: Res<Skills>,
    cams: Query<(&Camera, &Transform), With<WorldCamera>>,
    hero: Query<&Transform, (With<Hero>, Without<WorldCamera>)>,
    npcs: Query<(&Transform, &Npc, &benilla_app::host::NetEntity), Without<WorldCamera>>,
    mut labels: Query<(Entity, &NpcLabel, &mut Node)>,
    mut marks: Query<(&ChildOf, &mut Text, &mut TextColor), With<LabelMark>>,
    mut commands: Commands,
) {
    let cam = cams.iter().find(|(c, _)| c.is_active);
    let me = hero.single().ok().map(|t| t.translation);
    for (label_e, label, mut node) in &mut labels {
        let Ok((tf, npc, net)) = npcs.get(label.0) else {
            // Its person is gone.
            commands.entity(label_e).despawn();
            continue;
        };
        let range = if npc.quest {
            QUEST_NAME_RANGE
        } else {
            NAME_RANGE
        };
        let near = me.is_some_and(|m| flat(tf.translation - m).length() < range);
        let head = tf.translation + Vec3::Y * HEAD * net.scale.max(0.3);
        let at = cam
            .filter(|_| near)
            .and_then(|(c, ct)| c.world_to_viewport(&GlobalTransform::from(*ct), head).ok());
        match at {
            Some(p) => {
                node.display = Display::Flex;
                node.left = Val::Px(p.x - LABEL_W / 2.0);
                node.top = Val::Px(p.y - LABEL_H);
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }
    for (parent, mut text, mut color) in &mut marks {
        let Ok((_, label, _)) = labels.get(parent.parent()) else {
            continue;
        };
        let Ok((_, npc, _)) = npcs.get(label.0) else {
            continue;
        };
        let (s, c) = marker(&quests, &skills, npc.entry).unwrap_or(("", MARK));
        if text.0 != s {
            text.0 = s.to_string();
        }
        color.0 = rgb(c);
    }
}

/// A click on a floating name talks to its person.
pub(super) fn label_clicks(
    labels: Query<(&Interaction, &NpcLabel), Changed<Interaction>>,
    mut talk: ResMut<TalkOrder>,
    mut target: ResMut<super::combat::Target>,
    mut order: ResMut<super::hero::MoveOrder>,
) {
    for (i, label) in &labels {
        if *i == Interaction::Pressed {
            talk.0 = Some(label.0);
            target.attacking = false;
            order.0 = None;
        }
    }
}

/// Stands placed people on the ground, and clears away bystanders who stand indoors.
pub(super) fn settle(
    time: Res<Time>,
    world: WorldPoint,
    mut commands: Commands,
    mut npcs: Query<(Entity, &mut Transform, &mut Npc)>,
) {
    let dt = time.delta_secs();
    for (e, mut tf, mut npc) in &mut npcs {
        npc.age += dt;
        if npc.snap {
            if let Some(h) = world.terrain_height_under(tf.translation) {
                if (tf.translation.y - h).abs() > 0.01 {
                    tf.translation.y = h;
                }
            }
        }
        if !npc.quest && npc.age < INDOOR_CHECK_S && world.indoors_at(tf.translation) {
            debug!("hearthmoor: {} stands indoors; cleared", npc.name);
            commands.entity(e).despawn();
        }
    }
}

/// Opens the talk once the hero is close enough, and turns the person to face it.
pub(super) fn reach_talk(
    zone: Res<Zone>,
    mut talk: ResMut<TalkOrder>,
    mut dialog: ResMut<Dialog>,
    quests: Res<Quests>,
    skills: Res<Skills>,
    mut chronicle: ResMut<Chronicle>,
    hero: Query<&Transform, With<Hero>>,
    mut npcs: Query<(&mut Transform, &Npc), Without<Hero>>,
) {
    let Some(e) = talk.0 else { return };
    let (Ok(me), Ok((mut tf, npc))) = (hero.single(), npcs.get_mut(e)) else {
        talk.0 = None;
        return;
    };
    if flat(tf.translation - me.translation).length() > TALK_RANGE {
        return;
    }
    talk.0 = None;
    let to_hero = me.translation - tf.translation;
    tf.rotation = Quat::from_rotation_y(units::yaw_toward(to_hero));
    // A vendor with nothing else to say opens the shop at once.
    if zone.vendor(npc.entry).is_some()
        && super::dialog::options(&quests, &skills, npc.entry).is_empty()
    {
        dialog.trade = Some(e);
        return;
    }
    chronicle.cue(super::sounds::TALK_OPEN);
    dialog.open(e, npc.entry, &npc.name, &quests, &skills);
}
