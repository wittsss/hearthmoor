//! The `hearthmoor` launcher: the benilla client booted with no server into Hearthmoor, the
//! top-down RPG in `hearthmoor-game`. A shim like `benilla`'s, carrying the
//! build stamp.

use benilla_app::BuildId;

fn main() -> benilla_app::AppExit {
    hearthmoor_game::run(BuildId {
        version: env!("CARGO_PKG_VERSION"),
        describe: env!("BENILLA_GIT_DESCRIBE"),
        sha: env!("BENILLA_GIT_SHA"),
        short: env!("BENILLA_GIT_SHORT"),
        date: env!("BENILLA_GIT_DATE"),
        profile: env!("BENILLA_PROFILE"),
        project_dir: env!("BENILLA_PROJECT_DIR"),
        ..Default::default()
    })
}
