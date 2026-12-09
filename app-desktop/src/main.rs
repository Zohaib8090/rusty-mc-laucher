//! Native Rust desktop entry point for Linux and Windows.

mod prepare_job;

use std::cell::RefCell;
use std::rc::Rc;

use mc_account::{AccountConfig, AccountSession};
use mc_core::{InstanceProfile, ProfileManager, RuntimeKind};
use rusty_ui::{InstanceItem, LauncherWindow};
use slint::{ComponentHandle, ModelRc, VecModel};

fn to_ui_item(profile: &InstanceProfile) -> InstanceItem {
    let runtime_label = match profile.runtime {
        RuntimeKind::RustEngine => "Rust Engine",
        RuntimeKind::JavaEdition => "Java Edition",
    };
    let status_label = match profile.runtime {
        RuntimeKind::RustEngine => "Native Ready",
        RuntimeKind::JavaEdition => "AOT Converted",
    };
    let memory_gb = (profile.memory_mb as f32) / 1024.0;
    InstanceItem {
        id: profile.id.clone().into(),
        name: profile.name.clone().into(),
        mc_version: profile.mc_version.clone().into(),
        runtime_label: runtime_label.into(),
        memory_label: format!("{memory_gb:.1} GB / 16 GB").into(),
        status_label: status_label.into(),
    }
}

fn sync_instances(window: &LauncherWindow, mgr: &ProfileManager) {
    let items: Vec<InstanceItem> = mgr.list_profiles().iter().map(to_ui_item).collect();
    window.set_instances(ModelRc::new(VecModel::from(items)));
}

/// The one rule for Play: it needs a Microsoft sign-in that owns Minecraft: Java Edition.
/// Returns the message to show when Play is refused.
fn launch_decision(session: &AccountSession) -> Result<(), String> {
    let gate = session.play_gate();
    if gate.is_allowed() {
        Ok(())
    } else {
        Err(gate.message())
    }
}

fn apply_gate(window: &LauncherWindow, session: &AccountSession) {
    let gate = session.play_gate();
    window.set_active_account(session.display_name().into());
    window.set_play_enabled(gate.is_allowed());
    window.set_play_block_message(gate.message().into());
}

fn main() -> Result<(), slint::PlatformError> {
    // Release builds start signed out (Microsoft login stays off until Mojang approves the app),
    // so Play is disabled there. Debug builds start with a developer account.
    let session = Rc::new(RefCell::new(AccountSession::startup(&AccountConfig::default())));
    let mgr = Rc::new(RefCell::new(ProfileManager::with_default_instances()));

    let window = LauncherWindow::new()?;
    apply_gate(&window, &session.borrow());
    sync_instances(&window, &mgr.borrow());

    let win_weak = window.as_weak();
    let mgr_create = Rc::clone(&mgr);
    window.on_create_instance_clicked(move || {
        let mut mgr_mut = mgr_create.borrow_mut();
        let next_idx = mgr_mut.list_profiles().len() + 1;
        mgr_mut.create_profile(
            format!("instance-{next_idx}"),
            format!("Fabric Instance {next_idx}"),
            "1.21.1",
            RuntimeKind::RustEngine,
            4096,
        );
        if let Some(win) = win_weak.upgrade() {
            sync_instances(&win, &mgr_mut);
            win.set_status_banner(format!("Created Fabric Instance {next_idx}").into());
        }
    });

    let win_weak = window.as_weak();
    let session_launch = Rc::clone(&session);
    window.on_launch_instance_clicked(move |id| {
        if let Some(win) = win_weak.upgrade() {
            // Checked again here, not only by the disabled button.
            match launch_decision(&session_launch.borrow()) {
                Ok(()) => {
                    win.set_status_banner(format!("Preparing the game for '{id}'...").into());
                    let weak = win.as_weak();
                    let started = prepare_job::start(false, move |text, _finished| {
                        let weak = weak.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(w) = weak.upgrade() {
                                w.set_status_banner(text.into());
                            }
                        });
                    });
                    if let Err(e) = started {
                        win.set_status_banner(e.into());
                    }
                }
                Err(message) => win.set_status_banner(message.into()),
            }
        }
    });

    let win_weak = window.as_weak();
    window.on_inspect_instance_clicked(move |id| {
        if let Some(win) = win_weak.upgrade() {
            win.set_status_banner(format!("Selected instance '{id}'").into());
        }
    });

    let win_weak = window.as_weak();
    #[cfg(not(debug_assertions))]
    let session_switch = Rc::clone(&session);
    window.on_account_switch_clicked(move || {
        if let Some(win) = win_weak.upgrade() {
            #[cfg(debug_assertions)]
            let text = String::from("Debug build: developer account in use (not available in release builds)");
            #[cfg(not(debug_assertions))]
            let text = session_switch.borrow().play_gate().message();
            win.set_status_banner(text.into());
        }
    });

    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_is_refused_without_a_signed_in_owner() {
        let signed_out = AccountSession::signed_out();
        let message = launch_decision(&signed_out).unwrap_err();
        assert!(message.contains("Minecraft: Java Edition"));

        let blocked = AccountSession::login_failed(mc_account::AccountError::AppNotApproved);
        assert!(launch_decision(&blocked).unwrap_err().contains("Mojang has not approved"));

        let profile = mc_account::AccountProfile {
            uuid: "00000000-0000-0000-0000-000000000001".into(),
            username: "Steve".into(),
            kind: mc_account::AccountKind::Microsoft,
        };
        let not_owner = AccountSession::from_microsoft_login(profile.clone(), &["other_product"]);
        assert!(launch_decision(&not_owner).unwrap_err().contains("does not own"));
        let owner = AccountSession::from_microsoft_login(profile, &["game_minecraft"]);
        assert!(launch_decision(&owner).is_ok());
    }

    #[test]
    fn maps_instance_profile_to_ui_item() {
        let mgr = ProfileManager::with_default_instances();
        let item = to_ui_item(&mgr.list_profiles()[0]);
        assert_eq!(item.name, "Industrial Survival");
        assert_eq!(item.memory_label, "4.0 GB / 16 GB");
        assert_eq!(item.status_label, "Native Ready");
    }
}
