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

#[cfg(test)]
mod tests {
    use super::*;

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
