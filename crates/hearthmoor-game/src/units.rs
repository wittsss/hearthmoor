//! Local units, built the way the net layer builds streamed ones: a [`Guid`], a [`NetEntity`] and
//! an [`ObjectStore`] are all the attach, animation and spell-visual systems need. Effects go
//! through the same messages a server's packets raise ([`Fx`]).

use benilla_protocol::ObjectFields;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use benilla_app::host::{CastEvent, CastEventKind, PlaySeq, SpellGoTargets, SwingMessage};
use benilla_app::host::{CombatTextSpawn, TextBody};
use benilla_app::host::{Guid, NetEntity, ObjectStore, OfflineLink};
use benilla_protocol::messages::AttackerState;
use benilla_protocol::SessionEvent;

/// 1.12.1 `UNIT_FIELD_*` indices this module writes.
const FIELD_HEALTH: u16 = 22;
const FIELD_MAX_HEALTH: u16 = 28;
const FIELD_LEVEL: u16 = 34;
const FIELD_FACTION: u16 = 35;
const FIELD_BYTES_0: u16 = 36;
const FIELD_VIRTUAL_ITEM_DISPLAY: u16 = 37;
const FIELD_VIRTUAL_ITEM_INFO: u16 = 40;
const FIELD_BYTES_2: u16 = 164;
const FIELD_NPC_FLAGS: u16 = 147;

/// `UNIT_NPC_FLAGS` bits: a vendor, and one who repairs.
pub(super) const NPC_FLAG_VENDOR: u32 = 0x4;
pub(super) const NPC_FLAG_REPAIR: u32 = 0x4000;

/// `FactionTemplate.dbc`: friendly to players, and the hostile monster template.
pub(super) const FACTION_FRIENDLY: u32 = 35;
pub(super) const FACTION_MONSTER: u32 = 14;

const HIGH_CREATURE: u64 = 0xF130 << 48;
/// `HIGHGUID_GAMEOBJECT`.
pub(super) const HIGH_GAMEOBJECT: u64 = 0xF110 << 48;

/// 1.12.1 `OBJECT_FIELD_ENTRY` and `GAMEOBJECT_FIELD_*` indices (`UpdateFields.h` at 5875).
const FIELD_OBJECT_ENTRY: u16 = 3;
const FIELD_GO_DISPLAYID: u16 = 8;
const FIELD_GO_FLAGS: u16 = 9;
const FIELD_GO_ROTATION: u16 = 10;
const FIELD_GO_STATE: u16 = 14;
const FIELD_GO_POS_X: u16 = 15;
const FIELD_GO_POS_Y: u16 = 16;
const FIELD_GO_POS_Z: u16 = 17;
const FIELD_GO_FACING: u16 = 18;
const FIELD_GO_DYN_FLAGS: u16 = 19;
const FIELD_GO_FACTION: u16 = 20;
const FIELD_GO_TYPE_ID: u16 = 21;

/// `GO_STATE_READY`, the ready-to-interact state.
const GO_STATE_READY: u32 = 1;

/// `HITINFO_CRITICALHIT`, the critical-strike bit on `SwingMessage` / `AttackerState`.
pub(super) const HITINFO_CRITICAL: u32 = 0x80;

/// TARGET_FLAG_UNIT, the GO target mask of a cast on a unit.
const TARGET_FLAG_UNIT: u16 = 0x2;

/// Everything Hearthmoor spawned into the world.
#[derive(Component)]
pub(super) struct HmEntity;

pub(super) fn wow_to_bevy(p: [f32; 3]) -> Vec3 {
    Vec3::new(-p[1], p[2], -p[0])
}

/// The Bevy yaw that faces a model along `dir` (its XZ part).
pub(super) fn yaw_toward(dir: Vec3) -> f32 {
    (-dir.x).atan2(-dir.z)
}

pub(super) fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Turn `tf` toward `dir` smoothly.
pub(super) fn face(tf: &mut Transform, dir: Vec3, dt: f32) {
    let d = flat(dir);
    if d.length_squared() < 1e-4 {
        return;
    }
    let target = Quat::from_rotation_y(yaw_toward(d));
    tf.rotation = tf.rotation.slerp(target, (dt * 14.0).min(1.0));
}

/// One virtual item a unit holds: slot (0 main hand, 1 off hand, 2 ranged), its
/// `ItemDisplayInfo` id, and the item's class, subclass, material, inventory type and sheath.
pub(super) type Weapon = (u16, u32, u8, u8, u8, u8, u8);

pub(super) struct UnitSpec<'a> {
    pub serial: u64,
    pub display: u32,
    pub scale: f32,
    pub level: u32,
    pub faction: u32,
    /// `UNIT_FIELD_BYTES_0`: race, class, gender, power type.
    pub bytes0: u32,
    pub weapons: &'a [Weapon],
    /// `UNIT_FIELD_BYTES_2` byte 0: 0 stowed, 1 melee drawn, 2 ranged drawn.
    pub sheath: u8,
    pub health: u32,
    /// `UNIT_NPC_FLAGS`: what the person offers (vendor `0x4`, repair `0x4000`).
    pub npc_flags: u32,
}

/// Spawn a unit the attach builds a body for; the caller adds its own components.
pub(super) fn spawn_unit(commands: &mut Commands, spec: &UnitSpec, pos: Vec3, yaw: f32) -> Entity {
    let guid = HIGH_CREATURE | spec.serial;
    let mut pairs: Vec<(u16, u32)> = vec![
        (0, guid as u32),
        (1, (guid >> 32) as u32),
        // OBJECT_FIELD_TYPE: object | unit.
        (2, 0x9),
        (4, spec.scale.to_bits()),
        (FIELD_HEALTH, spec.health),
        (FIELD_MAX_HEALTH, spec.health),
        (FIELD_LEVEL, spec.level),
        (FIELD_FACTION, spec.faction),
        (FIELD_BYTES_0, spec.bytes0),
        (FIELD_BYTES_2, u32::from(spec.sheath)),
        (FIELD_NPC_FLAGS, spec.npc_flags),
    ];
    for &(slot, display, class, sub, material, inv, sheath) in spec.weapons {
        pairs.push((FIELD_VIRTUAL_ITEM_DISPLAY + slot, display));
        pairs.push((
            FIELD_VIRTUAL_ITEM_INFO + 2 * slot,
            u32::from(class)
                | u32::from(sub) << 8
                | u32::from(material) << 16
                | u32::from(inv) << 24,
        ));
        pairs.push((FIELD_VIRTUAL_ITEM_INFO + 2 * slot + 1, u32::from(sheath)));
    }
    commands
        .spawn((
            Guid(guid),
            NetEntity {
                kind: benilla_protocol::EntityKind::Unit,
                display_id: Some(spec.display),
                scale: spec.scale,
            },
            ObjectStore(ObjectFields::from_pairs(&pairs)),
            benilla_app::host::MovementState::default(),
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            HmEntity,
        ))
        .id()
}

pub(super) struct GameObjectSpec {
    pub serial: u64,
    pub entry: u32,
    pub go_type: u32,
    pub display: u32,
    pub scale: f32,
    pub rotation: [f32; 4],
}

/// Spawn a GameObject the attach builds a model for, grounded via `terrain_height_under` when the
/// terrain chunk is loaded; the caller adds its own components.
pub(super) fn spawn_gameobject(
    commands: &mut Commands,
    world: Option<&benilla_world::world_point::WorldPoint>,
    spec: &GameObjectSpec,
    wow_pos: [f32; 3],
    facing: f32,
) -> Entity {
    let mut pos = wow_to_bevy(wow_pos);
    if let Some(h) = world.and_then(|w| w.terrain_height_under(pos)) {
        pos.y = h;
    }
    let scale = if spec.scale > 0.0 { spec.scale } else { 1.0 };
    let guid = HIGH_GAMEOBJECT | (spec.serial & 0x0000_FFFF_FFFF_FFFF);
    let pairs: Vec<(u16, u32)> = vec![
        (0, guid as u32),
        (1, (guid >> 32) as u32),
        // OBJECT_FIELD_TYPE: object | gameobject.
        (2, 0x21),
        (FIELD_OBJECT_ENTRY, spec.entry),
        (4, scale.to_bits()),
        (FIELD_GO_DISPLAYID, spec.display),
        (FIELD_GO_FLAGS, 0),
        (FIELD_GO_ROTATION, spec.rotation[0].to_bits()),
        (FIELD_GO_ROTATION + 1, spec.rotation[1].to_bits()),
        (FIELD_GO_ROTATION + 2, spec.rotation[2].to_bits()),
        (FIELD_GO_ROTATION + 3, spec.rotation[3].to_bits()),
        (FIELD_GO_STATE, GO_STATE_READY),
        (FIELD_GO_POS_X, wow_pos[0].to_bits()),
        (FIELD_GO_POS_Y, wow_pos[1].to_bits()),
        (FIELD_GO_POS_Z, pos.y.to_bits()),
        (FIELD_GO_FACING, facing.to_bits()),
        (FIELD_GO_DYN_FLAGS, 0),
        (FIELD_GO_FACTION, 0),
        (FIELD_GO_TYPE_ID, spec.go_type),
    ];
    commands
        .spawn((
            Guid(guid),
            NetEntity {
                kind: benilla_protocol::EntityKind::GameObject,
                display_id: Some(spec.display),
                scale,
            },
            ObjectStore(ObjectFields::from_pairs(&pairs)),
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(facing)),
            Visibility::default(),
            HmEntity,
        ))
        .id()
}

/// Writes a unit's health; zero plays Death and holds the corpse pose.
pub(super) fn set_health(store: &mut ObjectStore, hp: f32, max: f32) {
    let hp = if hp <= 0.0 {
        0
    } else {
        hp.ceil().max(1.0) as u32
    };
    store.0.merge(ObjectFields::from_pairs(&[
        (FIELD_HEALTH, hp),
        (FIELD_MAX_HEALTH, max.max(1.0) as u32),
    ]));
}

/// Marks a unit dead. Over [`OfflineLink`] it sends `ObjectValues` with `FIELD_HEALTH = 0` so
/// `benilla-app` sees the `old > 0 -> new == 0` edge and plays the unit's death vocal
/// (`CreatureSoundData.death`), Death animation and `$DTH` death thud; without a link it writes
/// health directly.
pub(super) fn signal_death(
    link: Option<&OfflineLink>,
    guid: u64,
    store: &mut ObjectStore,
    max: f32,
) {
    if let Some(link) = link {
        if store.0.unit_health().unwrap_or(0) > 0 {
            let _ = link.events.send(SessionEvent::ObjectValues {
                guid,
                fields: ObjectFields::from_pairs(&[(FIELD_HEALTH, 0)]),
            });
            let _ = link.events.send(SessionEvent::ObjectUpdateEnd);
            return;
        }
    }
    set_health(store, 0.0, max);
}

/// Brings a dead unit back. Over [`OfflineLink`] it sends `ObjectValues` with the new health so
/// `benilla-app` sees the `old == 0 -> new > 0` edge and runs its revive arm (`PLAYER_ALIVE`, the
/// item unlock), the mirror of [`signal_death`]; without a link it writes health directly.
pub(super) fn signal_revive(
    link: Option<&OfflineLink>,
    guid: u64,
    store: &mut ObjectStore,
    hp: f32,
    max: f32,
) {
    if let Some(link) = link {
        if store.0.unit_health().unwrap_or(0) == 0 {
            let _ = link.events.send(SessionEvent::ObjectValues {
                guid,
                fields: ObjectFields::from_pairs(&[
                    (FIELD_HEALTH, hp.ceil().max(1.0) as u32),
                    (FIELD_MAX_HEALTH, max.max(1.0) as u32),
                ]),
            });
            let _ = link.events.send(SessionEvent::ObjectUpdateEnd);
            return;
        }
    }
    set_health(store, hp, max);
}

/// The messages that make a local swing or cast look like a server's.
#[derive(SystemParam)]
pub(super) struct Fx<'w> {
    seq: ResMut<'w, PlaySeq>,
    casts: MessageWriter<'w, CastEvent>,
    gos: MessageWriter<'w, SpellGoTargets>,
    swings: MessageWriter<'w, SwingMessage>,
    text: MessageWriter<'w, CombatTextSpawn>,
    link: Option<Res<'w, OfflineLink>>,
}

impl Fx<'_> {
    /// Returns the offline link when running inside the full client.
    pub(super) fn link(&self) -> Option<&OfflineLink> {
        self.link.as_deref()
    }

    /// `SMSG_SPELL_GO`: the spell's cast kit on the caster and its impact on each hit unit.
    pub(super) fn cast(&mut self, caster: Entity, spell: u32, hits: &[Entity]) {
        let seq = self.seq.next();
        self.casts.write(CastEvent {
            entity: caster,
            spell_id: spell,
            kind: CastEventKind::Go,
            seq,
            at: None,
        });
        self.gos.write(SpellGoTargets {
            caster: Some(caster),
            spell_id: spell,
            hits: hits.to_vec(),
            misses: Vec::new(),
            source: None,
            dest: None,
            target_mask: TARGET_FLAG_UNIT,
            ammo_display_id: None,
            seq,
            at: None,
        });
    }

    /// A melee swing routed through [`OfflineLink`] as `SMSG_ATTACKERSTATEUPDATE` when present so
    /// the client plays its swing whoosh, weapon impact sound, exertion/injury vocals, blood spurt
    /// and wound flinch on the clip's impact key. `melee_spell_id: 1` with `victim_state: 4`
    /// (interrupt) connects identically to a normal hit for audio, blood and flinch while keeping
    /// `displayed() == false` so `benilla-app` does not duplicate our floating damage number or
    /// combat-log line. Falls back to a bare [`SwingMessage`] without an offline link.
    pub(super) fn melee_swing(
        &mut self,
        attacker: Entity,
        attacker_guid: u64,
        victim: Entity,
        victim_guid: u64,
        damage: f32,
        crit: bool,
    ) {
        let hit_info = 0x2 | if crit { HITINFO_CRITICAL } else { 0 };
        if let Some(link) = &self.link {
            let _ = link.events.send(SessionEvent::AttackerState(AttackerState {
                attacker: attacker_guid,
                victim: victim_guid,
                hit_info,
                damage: damage.max(0.0).round() as u32,
                victim_state: 4,
                absorb: 0,
                resist: 0,
                blocked: 0,
                melee_spell_id: 1,
                school: 0,
            }));
            return;
        }
        let seq = self.seq.next();
        self.swings.write(SwingMessage {
            attacker,
            victim: Some(victim),
            hit_info,
            victim_state: 1,
            damage: damage.max(0.0).round() as u32,
            school: 0,
            displayed: false,
            seq,
        });
    }

    /// A floating damage number over a struck target: white for normal hits, yellow and larger
    /// for crits.
    pub(super) fn damage(&mut self, anchor: Entity, amount: f32, crit: bool) {
        let kind = if crit {
            DamageKind::Crit
        } else {
            DamageKind::Hit
        };
        self.number(anchor, amount, crit, damage_color(kind));
    }

    /// A floating grey word over `anchor` for a blow that did no damage: "Dodge", "Block".
    pub(super) fn avoid(&mut self, anchor: Entity, what: &'static str) {
        self.text.write(CombatTextSpawn {
            anchor,
            text: TextBody::Literal(what.into()),
            category: 3,
            color: Some(damage_color(DamageKind::Avoided)),
        });
    }

    /// A floating number over `anchor`, 0xAARRGGBB; a crit pops larger.
    pub(super) fn number(&mut self, anchor: Entity, amount: f32, crit: bool, color: u32) {
        let shown = amount.round().max(1.0) as i64;
        self.text.write(CombatTextSpawn {
            anchor,
            text: TextBody::Literal(shown.to_string()),
            category: if crit { 2 } else { 0 },
            color: Some(color),
        });
    }

    /// A floating word over `anchor`, such as a level-up.
    pub(super) fn word(&mut self, anchor: Entity, text: String, color: u32) {
        self.text.write(CombatTextSpawn {
            anchor,
            text: TextBody::Literal(text),
            category: 0,
            color: Some(color),
        });
    }
}

/// Outcome class for floating damage-number colour selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum DamageKind {
    Hit,
    Crit,
    /// A dodge or a block: nothing was dealt.
    Avoided,
}

pub(super) const COLOR_HIT: u32 = 0xFFFF_FFFF;
pub(super) const COLOR_CRIT: u32 = 0xFFFF_DE00;
pub(super) const COLOR_AVOIDED: u32 = 0xFFA0_A0A0;
pub(super) const COLOR_HURT: u32 = 0xFFFF_3030;
pub(super) const COLOR_LEVEL: u32 = 0xFFF2_CF6B;
/// A bleed's tick, and the name of an effect that lands.
pub(super) const COLOR_BLEED: u32 = 0xFFD0_4A4A;
pub(super) const COLOR_EFFECT: u32 = 0xFFE8_B068;

/// ARGB (`0xAARRGGBB`) colour for a floating damage outcome: white for hits, yellow for crits,
/// grey for a dodge or a block.
pub(super) const fn damage_color(kind: DamageKind) -> u32 {
    match kind {
        DamageKind::Hit => COLOR_HIT,
        DamageKind::Crit => COLOR_CRIT,
        DamageKind::Avoided => COLOR_AVOIDED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_color_matches_hit_crit_and_avoided() {
        assert_eq!(damage_color(DamageKind::Hit), 0xFFFF_FFFF);
        assert_eq!(damage_color(DamageKind::Crit), 0xFFFF_DE00);
        assert_eq!(damage_color(DamageKind::Avoided), 0xFFA0_A0A0);
        // Dodge and Block read grey: equal red, green and blue.
        let c = damage_color(DamageKind::Avoided);
        assert_eq!((c >> 16) & 0xFF, c & 0xFF);
        assert_eq!((c >> 8) & 0xFF, c & 0xFF);
    }

    #[test]
    fn spawn_gameobject_writes_guid_kind_and_descriptor() {
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let entity = {
            let mut commands = Commands::new(&mut queue, &world);
            spawn_gameobject(
                &mut commands,
                None,
                &GameObjectSpec {
                    serial: 42,
                    entry: 1731,
                    go_type: 3,
                    display: 310,
                    scale: 0.5,
                    rotation: [0.0, 0.0, 0.317, 0.948],
                },
                [-9074.68, 25.989, 97.504],
                0.646,
            )
        };
        queue.apply(&mut world);

        let guid = world.get::<Guid>(entity).unwrap();
        assert_eq!(guid.0, HIGH_GAMEOBJECT | 42);
        let net = world.get::<NetEntity>(entity).unwrap();
        assert_eq!(net.kind, benilla_protocol::EntityKind::GameObject);
        assert_eq!(net.display_id, Some(310));
        assert!((net.scale - 0.5).abs() < 1e-6);
        let store = world.get::<ObjectStore>(entity).unwrap();
        assert_eq!(store.0.object_entry(), Some(1731));
        assert_eq!(store.0.gameobject_type_id(), 3);
        assert_eq!(store.0.gameobject_state(), Some(GO_STATE_READY));
    }
}
