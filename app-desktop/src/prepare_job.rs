//! The launcher's "prepare the game" job: runs `mc_prepare::prepare_game` on a worker thread
//! (no Java needs to be installed; a temporary one is fetched and removed) and reports its
//! progress to a callback.

use mc_prepare::{prepare_game, Config};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// True while a preparation runs, so a second click does not start another.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The folder holding `research-lock.json` and the exporters: `RUSTY_ENGINE_ROOT`, else
/// `engine-root` next to the program, else the source tree's `starling-mit` (development).
pub fn engine_root() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(v) = std::env::var_os("RUSTY_ENGINE_ROOT") {
        candidates.push(PathBuf::from(v));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("engine-root"));
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../starling-mit"));
    candidates.into_iter().find(|c| c.join("research-lock.json").is_file())
}

/// The launcher's data folder: downloaded game files, prepared resources, the temporary Java.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("rusty-launcher")
}

/// Starts preparing on a worker thread. `report(text, finished)` is called from that thread.
/// Returns an error text at once when one is already running or no engine folder exists.
pub fn start(with_sounds: bool, report: impl Fn(String, bool) + Send + Sync + 'static) -> Result<(), String> {
    let root = engine_root().ok_or("The engine files (research-lock.json) were not found.")?;
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Preparing is already running.".into());
    }
    let data = data_dir();
    let config = Config { root, output: data.join("prepared"), data_dir: data, with_sounds };
    let report = Arc::new(report);
    std::thread::spawn(move || {
        let r1 = Arc::clone(&report);
        let r2 = Arc::clone(&report);
        let cancel = AtomicBool::new(false);
        let result = prepare_game(
            &config,
            &cancel,
            &move |m| r1(m, false),
            &move |f| r2(format!("Preparing the game files: {}%", (f * 100.0) as u32), false),
        );
        RUNNING.store(false, Ordering::SeqCst);
        match result {
            Ok(dir) => report(format!("Game files are ready in {}", dir.display()), true),
            Err(e) => report(format!("Preparing failed: {e}"), true),
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dev_engine_root_is_found_in_the_source_tree() {
        let root = engine_root().expect("starling-mit/research-lock.json exists in the repo");
        assert!(root.join("research-lock.json").is_file());
    }

    #[test]
    fn the_data_folder_is_the_launchers_own() {
        assert!(data_dir().ends_with("rusty-launcher"));
    }
}
