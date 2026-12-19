//! The interface sounds Hearthmoor plays: `SoundEntries` names from the client's own data, played
//! through the client's `PlaySoundByName` path ([`super::ui::Chronicle::cue`]).

/// A talk window opens or closes (`iQuestLogOpenA`, `iQuestLogCloseA`).
pub(super) const TALK_OPEN: &str = "igQuestListOpen";
pub(super) const TALK_CLOSE: &str = "igQuestLogClose";
/// A quest is taken (`iQuestActivate`).
pub(super) const QUEST_ACCEPT: &str = "QUESTADDED";
/// Every objective of a quest is met (`igTextPopupPing02`).
pub(super) const QUEST_READY: &str = "TutorialPopup";
/// A quest is handed in (`iQuestComplete`).
pub(super) const QUEST_COMPLETE: &str = "igQuestListComplete";
/// A skill gains a level (`LevelUp`).
pub(super) const LEVEL_UP: &str = "LEVELUPSOUND";
/// A quest item drops into the pack (`LootCoinSmall`).
pub(super) const LOOT: &str = "LOOTWINDOWCOINSOUND";
/// A foe is picked (`iSelectTarget`).
pub(super) const SELECT_FOE: &str = "igCreatureAggroSelect";

/// Effective interface/effects volume from master and effects sliders (`[0.0, 1.0]`).
pub(super) fn effective_effects(master: f32, effects: f32) -> f32 {
    let clamp = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    clamp(master) * clamp(effects)
}

/// Whether Hearthmoor's UI cues should be sent to the client's sound queue.
pub(super) fn cues_audible(master: f32, effects: f32) -> bool {
    effective_effects(master, effects) > 0.0
}

/// Pushes Hearthmoor's configured volumes into the client's sound config.
pub(super) fn apply_volumes(
    commands: &mut bevy::prelude::Commands,
    master: f32,
    music: f32,
    effects: f32,
) {
    benilla_app::host::set_sound_volumes(commands, master, music, effects);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_mute_when_master_or_effects_is_zero() {
        assert!(cues_audible(1.0, 1.0));
        assert!(cues_audible(0.5, 0.2));
        assert!(!cues_audible(0.0, 1.0));
        assert!(!cues_audible(1.0, 0.0));
        assert!(!cues_audible(f32::NAN, 1.0));
        assert!(!cues_audible(1.0, -0.5));
        assert_eq!(effective_effects(1.5, 0.5), 0.5);
    }

    /// Every name resolves in the client's interface-sound table, as `PlaySoundByName` looks it up.
    #[test]
    fn every_cue_is_in_the_client() {
        let data = benilla_formats::wow_data_or_skip!();
        let mut chain = benilla_formats::open_chain(&data).expect("open chain");
        let kits = benilla_formats::load_sound_kit_catalog(&mut chain).expect("sound kits");
        for name in [
            TALK_OPEN,
            TALK_CLOSE,
            QUEST_ACCEPT,
            QUEST_READY,
            QUEST_COMPLETE,
            LEVEL_UP,
            LOOT,
            SELECT_FOE,
        ] {
            assert!(kits.interface_sound(name).is_some(), "{name}");
        }
    }
}
