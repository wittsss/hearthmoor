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
pub use crate::lanes::Stamp;

// Floating combat text and interface sounds.
pub use crate::combat_text::{CombatTextSpawn, TextBody};
pub use crate::sound::MessageSounds;

// The stock UI: its Lua VM, whether it is up, and whether the pointer is over it.
pub use crate::script_calls::HostedVm;
pub use crate::ui_script::lifecycle::ingame_ui_up;
pub use crate::ui_script::PointerOverUi;

// States a game reads: the hovered unit, the local player, the loading cover, capture mode (the
// server-less run, with the player controller off) and the character roster.
pub use crate::glue_session::roster::Roster;
pub use crate::loading_screen::LoadingScreen;
pub use crate::player::state::Player;
pub use crate::run_mode::CaptureMode;
pub use crate::target::Hovered;
