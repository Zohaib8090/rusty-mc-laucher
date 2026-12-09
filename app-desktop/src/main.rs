//! Native Rust desktop entry point for Linux and Windows.

use std::cell::RefCell;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use mc_account::{create_offline_account, AccountProfile};
use mc_core::{
    launch_vanilla, InstanceProfile, LauncherCoreError, LogStream, LaunchOptions, MojangEndpoints,
    ProfileManager, RuntimeKind, UreqFetcher,
};
use rusty_ui::{InstanceItem, LauncherWindow};
use slint::{ComponentHandle, ModelRc, VecModel};

/// Per-user data folder: shared game files under `minecraft/`, one folder per instance under `instances/`.
fn data_dir() -> PathBuf {
    if cfg!(windows) {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("rusty-launcher");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("rusty-launcher");
        }
    }
    match std::env::var("HOME") {
        Ok(home) => PathBuf::from(home).join(".local/share/rusty-launcher"),
        Err(_) => PathBuf::from("rusty-launcher-data"),
    }
}

/// Shows `message` in the status banner. Safe to call from any thread.
fn post_banner(win: &slint::Weak<LauncherWindow>, message: String) {
    let _ = win.upgrade_in_event_loop(move |w| w.set_status_banner(message.into()));
}

/// Downloads what is missing, starts the game, and reports progress. Runs on a background thread.
fn run_vanilla_launch(
    win: &slint::Weak<LauncherWindow>,
    profile: &InstanceProfile,
    account: &AccountProfile,
) -> Result<String, LauncherCoreError> {
    let game_dir = data_dir().join("instances").join(&profile.id);
    let logs_dir = game_dir.join("logs");
    fs::create_dir_all(&logs_dir)?;
    // One console log per launch; each line is written as the game prints it.
    let log = Arc::new(Mutex::new(File::create(logs_dir.join("latest-console.log"))?));

    let opts = LaunchOptions {
        username: account.username.clone(),
        uuid: account.uuid.clone(),
        game_dir,
        memory_mb: profile.memory_mb,
        launcher_name: "rusty-launcher".to_string(),
        launcher_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let mut progress = |step: &str| post_banner(win, format!("{}: {step}", profile.name));
    let log_sink = Arc::clone(&log);
    let mut child = launch_vanilla(
        &UreqFetcher::new(),
        &MojangEndpoints::default(),
        &data_dir().join("minecraft"),
        &profile.mc_version,
        &opts,
        &mut progress,
        move |stream, line| {
            let tag = match stream {
                LogStream::Stdout => "",
                LogStream::Stderr => "[err] ",
            };
            if let Ok(mut file) = log_sink.lock() {
                let _ = writeln!(file, "{tag}{line}");
            }
        },
    )?;
    post_banner(win, format!("{} is running", profile.name));
    let status = child.wait()?;
    let code = status
        .code()
        .map_or_else(|| "unknown".to_string(), |c| c.to_string());
    Ok(format!("{} closed (exit code {code})", profile.name))
}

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
    window.set_active_account(account.username.clone().into());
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
    let mgr_launch = Rc::clone(&mgr);
    let launch_account = account.clone();
    let launch_busy = Arc::new(AtomicBool::new(false));
    window.on_launch_instance_clicked(move |id| {
        let Some(win) = win_weak.upgrade() else {
            return;
        };
        let profile = mgr_launch
            .borrow()
            .list_profiles()
            .iter()
            .find(|p| p.id == id.as_str())
            .cloned();
        let Some(profile) = profile else {
            win.set_status_banner(format!("Instance '{id}' not found").into());
            return;
        };
        if launch_busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            win.set_status_banner("A launch is already in progress".into());
            return;
        }
        win.set_status_banner(format!("Preparing {}...", profile.name).into());
        let weak = win_weak.clone();
        let account = launch_account.clone();
        let busy = Arc::clone(&launch_busy);
        thread::spawn(move || {
            let message = match run_vanilla_launch(&weak, &profile, &account) {
                Ok(done) => done,
                Err(err) => format!("Could not launch {}: {err}", profile.name),
            };
            post_banner(&weak, message);
            busy.store(false, Ordering::SeqCst);
        });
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
