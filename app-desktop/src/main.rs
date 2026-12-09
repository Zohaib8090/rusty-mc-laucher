//! Native Rust desktop entry point for Linux and Windows.

use std::cell::RefCell;
use std::rc::Rc;

use mc_account::create_offline_account;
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

fn main() -> Result<(), slint::PlatformError> {
    let account = create_offline_account("Zohaib").expect("valid offline username");
    let mgr = Rc::new(RefCell::new(ProfileManager::with_default_instances()));

    let window = LauncherWindow::new()?;
    window.set_active_account(account.username.into());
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
    window.on_launch_instance_clicked(move |id| {
        if let Some(win) = win_weak.upgrade() {
            win.set_status_banner(format!("Prepared launch for instance '{id}'").into());
        }
    });

    let win_weak = window.as_weak();
    window.on_inspect_instance_clicked(move |id| {
        if let Some(win) = win_weak.upgrade() {
            win.set_status_banner(format!("Selected instance '{id}'").into());
        }
    });

    let win_weak = window.as_weak();
    window.on_account_switch_clicked(move || {
        if let Some(win) = win_weak.upgrade() {
            win.set_status_banner(
                "Offline mode active (Microsoft login awaits Mojang app approval)".into(),
            );
        }
    });

    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_instance_profile_to_ui_item() {
        let mgr = ProfileManager::with_default_instances();
        let item = to_ui_item(&mgr.list_profiles()[0]);
        assert_eq!(item.name, "Industrial Survival");
        assert_eq!(item.memory_label, "4.0 GB / 16 GB");
        assert_eq!(item.status_label, "Native Ready");
    }
}
