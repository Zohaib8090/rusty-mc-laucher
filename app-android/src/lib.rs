//! Android entry point for Rusty-Launcher sharing `rusty-ui`, `mc-core`, and `mc-account`.

use mc_account::{AccountConfig, AccountSession};
use mc_core::ProfileManager;

/// The session the app starts with: signed out in release builds (Play disabled until a
/// Microsoft sign-in confirms ownership), a developer account in debug builds.
pub fn startup_session() -> AccountSession {
    AccountSession::startup(&AccountConfig::default())
}

/// Returns the name to show and the default instance count for platform initialization.
pub fn init_summary() -> (String, usize) {
    let session = startup_session();
    let mgr = ProfileManager::with_default_instances();
    (session.display_name(), mgr.list_profiles().len())
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    use slint::ComponentHandle;
    slint::android::init(app).expect("failed to initialize Slint Android backend");
    let session = startup_session();
    let gate = session.play_gate();
    let window = rusty_ui::LauncherWindow::new().expect("failed to create LauncherWindow");
    window.set_active_account(session.display_name().into());
    window.set_play_enabled(gate.is_allowed());
    window.set_play_block_message(gate.message().into());
    window.run().expect("Slint Android event loop failed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_init_summary_uses_shared_core() {
        let (user, count) = init_summary();
        #[cfg(debug_assertions)]
        assert_eq!(user, "DebugPlayer");
        #[cfg(not(debug_assertions))]
        assert_eq!(user, "Not signed in");
        assert_eq!(count, 2);
    }

    #[test]
    fn play_is_disabled_in_release_until_ownership_is_confirmed() {
        let gate = startup_session().play_gate();
        if mc_account::OFFLINE_COMPILED {
            assert!(gate.is_allowed());
        } else {
            assert!(!gate.is_allowed());
        }
    }
}
