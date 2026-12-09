//! Prepare the game's resources in one call, with nothing for the player to install.
//!
//! 1. Download the pinned Minecraft files from Mojang (version file, client and server jars,
//!    this system's libraries, the asset index and its files), each checked against its sha1.
//! 2. Fetch Mojang's own Java for the exporters ([`mc_java_runtime`]).
//! 3. Run `horizon-prepare`.
//! 4. Remove that Java again, also when a step failed or was cancelled.
//!
//! The pins (version, version-file sha1, Java major) come from the `research-lock.json` in `root`.

use mc_java_runtime::{download_all, http_fetch, install, Job};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub type Log<'a> = &'a (dyn Fn(String) + Sync);
pub type Progress<'a> = &'a (dyn Fn(f32) + Sync);

pub struct Config {
    /// The folder with `research-lock.json` (and the exporters' sources or precompiled classes).
    pub root: PathBuf,
    /// Where the downloaded game files and the temporary Java go.
    pub data_dir: PathBuf,
    /// Where the prepared resources go.
    pub output: PathBuf,
    /// Also download the sounds (about 377 MB).
    pub with_sounds: bool,
}

/// Mojang's name for this system in a library rule.
fn rule_os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "osx",
        "windows" => "windows",
        _ => "linux",
    }
}

/// Whether a library's rules let this system use it: the last rule that matches decides.
fn library_allowed(library: &Value, os: &str) -> bool {
    let Some(rules) = library["rules"].as_array() else { return true };
    rules
        .iter()
        .rfind(|r| r["os"]["name"].as_str().is_none_or(|n| n == os))
        .is_some_and(|r| r["action"] == "allow")
}

fn str_of(v: &Value, key: &str) -> Result<String, String> {
    v[key].as_str().map(String::from).ok_or_else(|| format!("Mojang's version file has no {key}"))
}

/// A path from Mojang's files, refused if it could leave the folder.
fn safe(path: &str) -> Result<PathBuf, String> {
    let ok = !path.contains('\\') && Path::new(path).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    ok.then(|| PathBuf::from(path)).ok_or_else(|| format!("Unsafe path {path:?} in Mojang's files"))
}

/// The files to download for `version_json`, into `dir` (the layout `horizon-prepare` is told).
pub fn game_jobs(version_json: &Value, assets_index: &Value, dir: &Path, os: &str, with_sounds: bool) -> Result<Vec<Job>, String> {
    let mut jobs = Vec::new();
    for (key, name) in [("client", "client.jar"), ("server", "server.jar")] {
        let d = &version_json["downloads"][key];
        jobs.push(Job { url: str_of(d, "url")?, sha1: str_of(d, "sha1")?, path: dir.join(name) });
    }
    for lib in version_json["libraries"].as_array().into_iter().flatten() {
        let Some(art) = lib["downloads"].get("artifact").filter(|a| a.is_object()) else { continue };
        if !library_allowed(lib, os) {
            continue;
        }
        jobs.push(Job { url: str_of(art, "url")?, sha1: str_of(art, "sha1")?, path: dir.join("libraries-maven").join(safe(&str_of(art, "path")?)?) });
    }
    for (name, o) in assets_index["objects"].as_object().into_iter().flatten() {
        if !with_sounds && name.starts_with("minecraft/sounds") {
            continue;
        }
        let h = str_of(o, "hash")?;
        if h.len() < 2 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("Bad asset hash {h:?}"));
        }
        jobs.push(Job { url: format!("https://resources.download.minecraft.net/{}/{h}", &h[..2]), sha1: h.clone(), path: dir.join("assets/objects").join(&h[..2]).join(&h) });
    }
    Ok(jobs)
}

fn fetch_to(url: &str, sha1: &str, path: &Path) -> Result<Vec<u8>, String> {
    if mc_java_runtime::sha1_file(path).as_deref() == Some(sha1) {
        return fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    }
    let job = Job { url: url.into(), sha1: sha1.into(), path: path.into() };
    download_all(std::slice::from_ref(&job), 1, &http_fetch, &AtomicBool::new(false), &|_| {})?;
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Downloads the pinned game files into `dir`; returns the version file's path.
pub fn download_game(root: &Path, dir: &Path, with_sounds: bool, cancel: &AtomicBool, log: Log) -> Result<PathBuf, String> {
    let lock: Value = serde_json::from_slice(&fs::read(root.join("research-lock.json")).map_err(|e| format!("research-lock.json: {e}"))?)
        .map_err(|e| format!("research-lock.json: {e}"))?;
    let version = str_of(&lock["minecraft"], "version")?;
    let pin = str_of(&lock["minecraft"], "manifest_sha1")?;
    let vpath = dir.join("version-pinned.json");
    let body = fetch_to(&format!("https://piston-meta.mojang.com/v1/packages/{pin}/{version}.json"), &pin, &vpath)?;
    let ver: Value = serde_json::from_slice(&body).map_err(|e| format!("version file: {e}"))?;
    let ai = &ver["assetIndex"];
    let ipath = dir.join("assets/indexes").join(format!("{}.json", safe(&str_of(ai, "id")?)?.display()));
    let index: Value = serde_json::from_slice(&fetch_to(&str_of(ai, "url")?, &str_of(ai, "sha1")?, &ipath)?).map_err(|e| format!("asset index: {e}"))?;
    let jobs = game_jobs(&ver, &index, dir, rule_os(), with_sounds)?;
    log(format!("Downloading Minecraft {version} from Mojang: {} files (those already here are kept)", jobs.len()));
    download_all(&jobs, 8, &http_fetch, cancel, log)?;
    Ok(vpath)
}

/// Prepares the resources into `config.output` and returns that folder. No Java has to be
/// installed: a temporary one is fetched and removed again.
pub fn prepare_game(config: &Config, cancel: &AtomicBool, log: Log, progress: Progress) -> Result<PathBuf, String> {
    let game = config.data_dir.join("minecraft");
    progress(0.0);
    let version_json = download_game(&config.root, &game, config.with_sounds, cancel, log)?;
    progress(0.3);
    let lock = horizon_prepare::artifacts::Lock::read(&config.root)?;
    let component = mc_java_runtime::component_for(lock.java_major as u32).ok_or_else(|| format!("No Mojang Java {} known", lock.java_major))?;
    let mut java = install(component, &config.data_dir.join("java"), 8, &http_fetch, cancel, log)?;
    progress(0.4);
    let options = horizon_prepare::Options {
        root: config.root.clone(),
        import: true,
        minecraft_dir: None,
        server_jar: Some(game.join("server.jar")),
        java_home: Some(java.home.clone()),
        inputs: horizon_prepare::artifacts::Inputs {
            version_json: Some(version_json),
            client_jar: Some(game.join("client.jar")),
            libraries_dir: Some(game.join("libraries-maven")),
            assets_dir: Some(game.join("assets")),
            prism_dir: None,
        },
        output: Some(config.output.clone()),
    };
    // horizon-prepare tries JAVA_HOME before the PATH and installed JDKs, so the fetched Java wins.
    // (Its `supply` hook is process-wide and set once, which would outlive the folder we remove.)
    let before = std::env::var_os("JAVA_HOME");
    std::env::set_var("JAVA_HOME", &java.home);
    let result = horizon_prepare::prepare_with_progress(&options, &|m| log(m.to_string()), &|f| progress(0.4 + 0.6 * f));
    match before {
        Some(v) => std::env::set_var("JAVA_HOME", v),
        None => std::env::remove_var("JAVA_HOME"),
    }
    if let Err(e) = java.remove() {
        log(format!("Could not remove the temporary Java: {e}"));
    } else {
        log("Temporary Java removed.".into());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn library_rules_follow_the_last_matching_rule() {
        let lib = json!({"rules":[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]});
        assert!(library_allowed(&lib, "linux"));
        assert!(!library_allowed(&lib, "osx"));
        let only_mac = json!({"rules":[{"action":"allow","os":{"name":"osx"}}]});
        assert!(!library_allowed(&only_mac, "linux"));
        assert!(library_allowed(&json!({}), "linux"));
    }

    #[test]
    fn jobs_cover_jars_libraries_and_assets_and_skip_sounds_unless_asked() {
        let ver = json!({
            "downloads":{"client":{"url":"https://x/c","sha1":"c1"},"server":{"url":"https://x/s","sha1":"s1"}},
            "libraries":[
                {"downloads":{"artifact":{"url":"https://x/a","sha1":"a1","path":"org/a/a.jar"}}},
                {"downloads":{"artifact":{"url":"https://x/m","sha1":"m1","path":"org/m/m.jar"}},"rules":[{"action":"allow","os":{"name":"osx"}}]},
                {"downloads":{"classifiers":{}}}
            ]});
        let idx = json!({"objects":{"minecraft/lang/en_us.json":{"hash":"abcdef","size":1},"minecraft/sounds/x.ogg":{"hash":"123456","size":1}}});
        let dir = Path::new("/d");
        let jobs = game_jobs(&ver, &idx, dir, "linux", false).unwrap();
        let paths: Vec<_> = jobs.iter().map(|j| j.path.to_string_lossy().into_owned()).collect();
        assert_eq!(paths, ["/d/client.jar", "/d/server.jar", "/d/libraries-maven/org/a/a.jar", "/d/assets/objects/ab/abcdef"]);
        assert_eq!(game_jobs(&ver, &idx, dir, "linux", true).unwrap().len(), 5);
        assert_eq!(game_jobs(&ver, &idx, dir, "osx", false).unwrap().len(), 5);
    }

    #[test]
    fn unsafe_paths_and_hashes_are_refused() {
        let ver = json!({"downloads":{"client":{"url":"u","sha1":"1"},"server":{"url":"u","sha1":"1"}},
            "libraries":[{"downloads":{"artifact":{"url":"u","sha1":"1","path":"../evil"}}}]});
        assert!(game_jobs(&ver, &json!({}), Path::new("/d"), "linux", false).is_err());
        let ver = json!({"downloads":{"client":{"url":"u","sha1":"1"},"server":{"url":"u","sha1":"1"}},"libraries":[]});
        let idx = json!({"objects":{"a":{"hash":"../..","size":1}}});
        assert!(game_jobs(&ver, &idx, Path::new("/d"), "linux", false).is_err());
    }
}
