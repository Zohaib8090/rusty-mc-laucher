//! Android entry point for Rusty-Launcher sharing `rusty-ui`, `mc-core`, and `mc-account`.

use mc_account::create_offline_account;
use mc_core::ProfileManager;

/// Returns default instance count and offline username for platform initialization.
pub fn init_summary() -> (String, usize) {
    let account = create_offline_account("Zohaib").expect("valid offline username");
    let mgr = ProfileManager::with_default_instances();
    (account.username, mgr.list_profiles().len())
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    use slint::ComponentHandle;
    slint::android::init(app).expect("failed to initialize Slint Android backend");
    let (username, _) = init_summary();
    let window = rusty_ui::LauncherWindow::new().expect("failed to create LauncherWindow");
    window.set_active_account(username.into());
    window.run().expect("Slint Android event loop failed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_init_summary_uses_shared_core() {
        let (user, count) = init_summary();
        assert_eq!(user, "Zohaib");
        assert_eq!(count, 2);
    }
}
