//! The surface a game built on top of the client ([`crate::run_offline`]) reaches it through: the
//! object mirror and the local units it builds, the animation and spell-visual messages that dress
//! them, combat text, interface sounds, the stock UI's Lua VM and the few states a game reads. Each
//! item lives where the client uses it; this module only names it, so the whole surface is one list.

// The object mirror: how a game makes units the attach, animation and visual systems pick up, and
// the offline link a stand-in server answers the client's requests on.
pub use crate::net::{ClientCommand, Guid, NetEntity, ObjectStore, OfflineLink, SelfPlayer};

// Animation, movement and spell visuals, raised as a server's packets would raise them.
pub use crate::creature_anim::select::{move_flags, MovementState};
pub use crate::creature_anim::{CastEvent, CastEventKind, PlaySeq, SpellGoTargets, SwingMessage};
// A melee swing's impact moment, the frame its key fires: what a game times its own hit feedback by.
pub use crate::creature_anim::SwingLanded;
pub use crate::lanes::Stamp;

// Floating combat text and interface sounds.
pub use crate::combat_text::{CombatTextSpawn, TextBody};
pub use crate::sound::MessageSounds;

// The stock UI: its Lua VM, whether it is up, and whether the pointer is over it.
pub use crate::script_calls::HostedVm;
pub use crate::ui_script::lifecycle::ingame_ui_up;
pub use crate::ui_script::PointerOverUi;

// The client's repair prices (`DurabilityCosts.dbc`, `DurabilityQuality.dbc`), which a stand-in
// server charges by so its bill matches the one the merchant window shows.
pub use crate::ui_merchant::RepairTables;

// States a game reads: the hovered unit, the local player, the loading cover, capture mode (the
// server-less run, with the player controller off), the character roster and the hit-flash tag.
pub use crate::glue_session::roster::Roster;
pub use crate::loading_screen::LoadingScreen;
pub use crate::player::state::Player;
pub use crate::run_mode::CaptureMode;
pub use crate::target::{HitFlash, Hovered};

// A stand-in server's hold on the client's own object index, for local units it hands to the
// client's windows: what a server's create and destroy would have written.

/// Lists a local unit in the client's object index under `guid`, as a streamed one would be, so
/// the client's windows (the loot window) can find it. Applied with the frame's commands.
pub fn index_local(
    commands: &mut bevy::prelude::Commands,
    guid: u64,
    entity: bevy::prelude::Entity,
) {
    commands.queue(move |world: &mut bevy::prelude::World| {
        world
            .resource_mut::<crate::net::GuidIndex>()
            .0
            .insert(guid, entity);
    });
}

/// Takes a local unit back out of the client's object index, if `guid` still names `entity`.
pub fn forget_local(
    commands: &mut bevy::prelude::Commands,
    guid: u64,
    entity: bevy::prelude::Entity,
) {
    commands.queue(move |world: &mut bevy::prelude::World| {
        let mut index = world.resource_mut::<crate::net::GuidIndex>();
        if index.0.get(&guid) == Some(&entity) {
            index.0.remove(&guid);
        }
    });
}

/// Arms the client's loot latch on `guid`, as its own `CMSG_LOOT` would, so a stand-in server's
/// `SMSG_LOOT_RESPONSE` for a corpse it opened (a click the game handled itself) is admitted.
pub fn arm_loot(commands: &mut bevy::prelude::Commands, guid: u64) {
    commands.queue(move |world: &mut bevy::prelude::World| {
        world.resource_mut::<crate::ui_loot::LootLatch>().0 = Some(guid);
    });
}
