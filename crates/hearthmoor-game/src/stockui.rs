//! The stock interface, trimmed to what Hearthmoor uses: the bags, the character window, the loot
//! and merchant windows, the casting bar, item tooltips and the popups and error lines they raise. The rest of FrameXML (the action bar,
//! unit frames, minimap, chat) duplicates Hearthmoor's own panels, so it is hidden once the UI is
//! up, and the stock key bindings that Hearthmoor's own keys mean something else by are cleared
//! for the session (never saved).

use bevy::prelude::*;

use benilla_app::host::HostedVm;

/// Lua to run on the stock UI, queued by Hearthmoor's buttons.
#[derive(Resource, Default)]
pub(super) struct StockCalls(pub(super) Vec<String>);

/// Hides the frames Hearthmoor replaces, keeping them hidden whatever their own scripts do, and
/// frees Hearthmoor's keys. B (bags) and C (character) keep their stock bindings.
const TRIM: &str = r#"
local function gone(name)
    local f = getglobal(name)
    if f then
        f:Hide()
        f.Show = f.Hide
    end
end
local frames = {
    "MainMenuBar", "MultiBarBottomLeft", "MultiBarBottomRight", "MultiBarLeft", "MultiBarRight",
    "PlayerFrame", "TargetFrame", "PartyMemberFrame1", "PartyMemberFrame2", "PartyMemberFrame3",
    "PartyMemberFrame4", "MinimapCluster", "BuffFrame", "TemporaryEnchantFrame",
    "DurabilityFrame", "ChatFrameMenuButton", "ChatFrameEditBox",
}
for i = 1, 7 do
    table.insert(frames, "ChatFrame" .. i)
    table.insert(frames, "ChatFrame" .. i .. "Tab")
end
for _, name in ipairs(frames) do
    gone(name)
end
-- Offline there is no realm to log out to.
if GameMenuButtonLogout then
    GameMenuButtonLogout:Disable()
end
-- The loot window opens beside the hero, clear of Hearthmoor's skills panel, instead of in the
-- left panel slot; Escape still closes it.
-- So does the merchant window.
if MerchantFrame then
    UIPanelWindows["MerchantFrame"] = nil
    table.insert(UISpecialFrames, "MerchantFrame")
    MerchantFrame:ClearAllPoints()
    MerchantFrame:SetPoint("CENTER", UIParent, "CENTER", -170, 40)
end
if LootFrame then
    UIPanelWindows["LootFrame"] = nil
    table.insert(UISpecialFrames, "LootFrame")
    LootFrame:ClearAllPoints()
    LootFrame:SetPoint("CENTER", UIParent, "CENTER", -230, 60)
end
-- Keep the stock cast bar visible above Hearthmoor's bottom HP/action bar for timed gathers.
if CastingBarFrame then
    if UIPARENT_MANAGED_FRAME_POSITIONS then
        UIPARENT_MANAGED_FRAME_POSITIONS["CastingBarFrame"] = nil
    end
    CastingBarFrame:ClearAllPoints()
    CastingBarFrame:SetPoint("BOTTOM", UIParent, "BOTTOM", 0, 175)
end
-- Hearthmoor's own keys: Tab picks a fight, 1 to 4 the abilities.
for _, key in ipairs({
    "TAB", "SHIFT-TAB", "CTRL-TAB",
    "1", "2", "3", "4", "SHIFT-1", "SHIFT-2", "SHIFT-3", "SHIFT-4",
}) do
    SetBinding(key)
end
"#;

/// Frees F1 (`TARGETSELF` in stock 1.12) for the dev-only note chat, session-only and never saved.
#[cfg(feature = "dev")]
const DEV_TRIM: &str = r#"SetBinding("F1")"#;

/// Trims the stock UI once it is up (run under [`benilla_app::host::ingame_ui_up`]), then runs
/// what Hearthmoor's buttons queue.
pub(super) fn trim(mut vm: HostedVm, mut calls: ResMut<StockCalls>, mut done: Local<bool>) {
    vm.run(|s| {
        let Some(s) = s else { return };
        // FrameXML must have defined its frames; the glue VM has no MainMenuBar.
        if !*done && s.run("assert(MainMenuBar and ContainerFrame1)").is_ok() {
            *done = true;
            match s.run(TRIM) {
                Ok(_) => {
                    info!("hearthmoor: stock UI trimmed to bags and character");
                    #[cfg(feature = "dev")]
                    if let Err(e) = s.run(DEV_TRIM) {
                        warn!("hearthmoor: dev key trim failed: {e}");
                    }
                }
                Err(e) => warn!("hearthmoor: stock UI trim failed: {e}"),
            }
        }
        if *done {
            for chunk in calls.0.drain(..) {
                if let Err(e) = s.run(&chunk) {
                    warn!("hearthmoor: stock UI call {chunk:?} failed: {e}");
                }
            }
        }
    });
}
