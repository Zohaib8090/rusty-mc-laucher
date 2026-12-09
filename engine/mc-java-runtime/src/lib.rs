//! A temporary Java runtime for the prepare step.
//!
//! `horizon-prepare` still runs Mojang's own code through Java to build its tables. The player
//! should not have to install Java for that, so this crate fetches the runtime Mojang itself
//! ships for the official launcher, checks every file against the sha1 Mojang lists, lays it out
//! as the launcher does (`<component>/<platform>/<component>/`, which `horizon-prepare` already
//! searches), and removes it again once preparing is done.
//!
//! The layout and the safety checks (no path or link may leave the runtime folder) follow the
//! MIT-licensed Starling launcher (`launcher/src/mojang.rs`, snapshot 97dd365553), written again
//! here. Nothing of Mojang's is stored in this repository.

use serde_json::Value;
use sha1::{Digest, Sha1};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// The index of Mojang's Java runtimes, the one the official launcher reads.
pub const INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// Fetches one URL. Callers pass [`http_fetch`], or a fake in tests.
pub type Fetch<'a> = &'a (dyn Fn(&str) -> Result<Vec<u8>, String> + Sync);

pub const CANCELLED: &str = "Java download cancelled.";

/// Mojang's component for a Java major version (newest component of each).
pub fn component_for(major: u32) -> Option<&'static str> {
    Some(match major {
        8 => "jre-legacy",
        16 => "java-runtime-alpha",
        17 => "java-runtime-gamma",
        21 => "java-runtime-delta",
        25 => "java-runtime-epsilon",
        _ => return None,
    })
}

/// Mojang's name for this system in its runtime index.
pub fn platform() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "mac-os-arm64",
        ("macos", "x86_64") => "mac-os",
        ("linux", "x86_64") => "linux",
        ("linux", "x86") => "linux-i386",
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("windows", "x86") => "windows-x86",
        _ => return None,
    })
}

#[cfg(feature = "http")]
pub fn http_fetch(url: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    if !url.starts_with("https://") {
        return Err(format!("{url}: only https downloads are allowed"));
    }
    let response = ureq::get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let mut body = Vec::new();
    response
        .into_reader()
        .take(512 * 1024 * 1024)
        .read_to_end(&mut body)
        .map_err(|e| format!("{url}: {e}"))?;
    Ok(body)
}

fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha1_file(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|b| sha1_hex(&b))
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key].as_str().map(String::from).ok_or_else(|| format!("Mojang's Java manifest has no {key}"))
}

/// A path from the manifest, refused if it could leave the folder.
fn relative(path: &str) -> Result<PathBuf, String> {
    let safe = !path.contains('\\') && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)));
    safe.then(|| PathBuf::from(path)).ok_or_else(|| format!("Unsafe path {path:?} in Mojang's Java manifest"))
}

/// Whether a link at `link` (relative to the runtime's home) pointing at `target` stays inside.
fn link_stays_inside(link: &Path, target: &str) -> bool {
    let mut depth = link.components().count().saturating_sub(1);
    for c in Path::new(target).components() {
        match c {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return false,
        }
    }
    true
}

fn fetch_checked(fetch: Fetch, url: &str, sha1: &str) -> Result<Vec<u8>, String> {
    let body = fetch(url)?;
    let got = sha1_hex(&body);
    if got == sha1 { Ok(body) } else { Err(format!("{url}: sha1 is {got}, Mojang lists {sha1}")) }
}

/// One file to fetch: its URL, the sha1 it must have and where it goes.
pub struct Job {
    pub url: String,
    pub sha1: String,
    pub path: PathBuf,
}

/// Fetches `jobs`, `threads` at a time, skipping files already there and whole.
pub fn download_all(jobs: &[Job], threads: usize, fetch: Fetch, cancel: &AtomicBool, log: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let failed: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, jobs.len().max(1)) {
            scope.spawn(|| {
                while let Some(job) = jobs.get(next.fetch_add(1, Relaxed)) {
                    if failed.lock().unwrap().is_some() {
                        break;
                    }
                    if cancel.load(Relaxed) {
                        failed.lock().unwrap().get_or_insert(CANCELLED.to_string());
                        break;
                    }
                    if sha1_file(&job.path).as_deref() != Some(job.sha1.as_str()) {
                        let got = fetch_checked(fetch, &job.url, &job.sha1).and_then(|body| {
                            fs::create_dir_all(job.path.parent().unwrap())
                                .and_then(|_| fs::write(&job.path, body))
                                .map_err(|e| format!("{}: {e}", job.path.display()))
                        });
                        if let Err(e) = got {
                            failed.lock().unwrap().get_or_insert(e);
                        }
                    }
                    let n = done.fetch_add(1, Relaxed) + 1;
                    if n % 200 == 0 {
                        log(format!("Java: {n} of {} files", jobs.len()));
                    }
                }
            });
        }
    });
    match failed.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// A runtime this crate put on disk. Call [`Installed::remove`] (or drop it) once preparing is
/// done; a runtime that was already there before is left alone.
#[derive(Debug)]
pub struct Installed {
    /// The Java home: it holds `bin/java`.
    pub home: PathBuf,
    folder: PathBuf,
    ours: bool,
}

impl Installed {
    /// Deletes the runtime this crate fetched. Does nothing for one that was already present.
    pub fn remove(&mut self) -> std::io::Result<()> {
        if self.ours && self.folder.exists() {
            fs::remove_dir_all(&self.folder)?;
        }
        self.ours = false;
        Ok(())
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

/// Fetches Mojang's runtime `component` into `runtime/<component>/<platform>/<component>/`.
/// Files already there and whole are kept, so a stopped download goes on where it stopped.
pub fn install(
    component: &str,
    runtime: &Path,
    threads: usize,
    fetch: Fetch,
    cancel: &AtomicBool,
    log: &(dyn Fn(String) + Sync),
) -> Result<Installed, String> {
    let platform = platform().ok_or("Mojang has no Java for this system")?;
    install_for(platform, component, runtime, threads, fetch, cancel, log)
}

pub fn install_for(
    platform: &str,
    component: &str,
    runtime: &Path,
    threads: usize,
    fetch: Fetch,
    cancel: &AtomicBool,
    log: &(dyn Fn(String) + Sync),
) -> Result<Installed, String> {
    let folder = runtime.join(component);
    let existed = folder.exists();
    let index: Value = serde_json::from_slice(&fetch(INDEX_URL)?).map_err(|e| format!("Mojang's Java index: {e}"))?;
    let entry = &index[platform][component][0];
    if entry.is_null() {
        return Err(format!("Mojang has no {component} for {platform}"));
    }
    let m = &entry["manifest"];
    let manifest: Value = serde_json::from_slice(&fetch_checked(fetch, &text(m, "url")?, &text(m, "sha1")?)?)
        .map_err(|e| format!("Mojang's {component} manifest: {e}"))?;
    let files = manifest["files"].as_object().ok_or_else(|| format!("Mojang's {component} manifest lists no files"))?;
    let home = folder.join(platform).join(component);
    let (mut jobs, mut executables, mut links) = (Vec::new(), Vec::new(), Vec::new());
    for (name, file) in files {
        let path = home.join(relative(name)?);
        match file["type"].as_str() {
            Some("file") => {
                let raw = &file["downloads"]["raw"];
                if file["executable"] == true {
                    executables.push(path.clone());
                }
                jobs.push(Job { url: text(raw, "url")?, sha1: text(raw, "sha1")?, path });
            }
            Some("link") => {
                let target = text(file, "target")?;
                if !link_stays_inside(Path::new(name), &target) {
                    return Err(format!("Unsafe link {target:?} in Mojang's {component} manifest"));
                }
                links.push((path, target));
            }
            _ => {}
        }
    }
    log(format!("Downloading Mojang's Java ({} files) for the prepare step", jobs.len()));
    let mut installed = Installed { home: home.clone(), folder, ours: !existed };
    // If anything below fails, `installed` is dropped and the half-fetched folder removed.
    download_all(&jobs, threads, fetch, cancel, log)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in &executables {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        for (path, target) in &links {
            let _ = fs::remove_file(path);
            fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| std::os::unix::fs::symlink(target, path))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    #[cfg(not(unix))]
    let _ = (executables, links);
    installed.home = home;
    Ok(installed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn fake(platform: &str, component: &str, files: &[(&str, &[u8])]) -> HashMap<String, Vec<u8>> {
        let mut web = HashMap::new();
        let mut manifest_files = serde_json::Map::new();
        for (name, body) in files {
            let url = format!("https://example.test/raw/{name}");
            web.insert(url.clone(), body.to_vec());
            manifest_files.insert(
                name.to_string(),
                serde_json::json!({"type":"file","executable":name.ends_with("java"),"downloads":{"raw":{"url":url,"sha1":sha1_hex(body),"size":body.len()}}}),
            );
        }
        let manifest = serde_json::to_vec(&serde_json::json!({ "files": manifest_files })).unwrap();
        let manifest_url = "https://example.test/manifest.json";
        let index = serde_json::json!({ platform: { component: [{"manifest": {"url": manifest_url, "sha1": sha1_hex(&manifest)}, "version": {"name": "25"}}] } });
        web.insert(manifest_url.into(), manifest);
        web.insert(INDEX_URL.into(), serde_json::to_vec(&index).unwrap());
        web
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mc-java-runtime-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn run(web: &HashMap<String, Vec<u8>>, dir: &Path) -> Result<Installed, String> {
        let fetch = |u: &str| web.get(u).cloned().ok_or_else(|| format!("404 {u}"));
        install_for("linux", "java-runtime-epsilon", dir, 2, &fetch, &AtomicBool::new(false), &|_| {})
    }

    #[test]
    fn installs_checks_and_removes() {
        let web = fake("linux", "java-runtime-epsilon", &[("bin/java", b"JAVA"), ("lib/modules", b"MODS")]);
        let dir = tmp("ok");
        let mut java = run(&web, &dir).unwrap();
        assert_eq!(fs::read(java.home.join("bin/java")).unwrap(), b"JAVA");
        assert!(java.home.ends_with("java-runtime-epsilon/linux/java-runtime-epsilon"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(java.home.join("bin/java")).unwrap().permissions().mode() & 0o111, 0o111);
        }
        java.remove().unwrap();
        assert!(!dir.join("java-runtime-epsilon").exists(), "runtime must be gone after remove");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_with_the_wrong_hash_is_refused_and_nothing_is_left() {
        let mut web = fake("linux", "java-runtime-epsilon", &[("bin/java", b"JAVA")]);
        web.insert("https://example.test/raw/bin/java".into(), b"TAMPERED".to_vec());
        let dir = tmp("bad");
        let err = run(&web, &dir).unwrap_err();
        assert!(err.contains("sha1"), "{err}");
        assert!(!dir.join("java-runtime-epsilon").exists(), "half-fetched runtime must be removed");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drop_removes_what_we_fetched_but_not_what_was_there() {
        let web = fake("linux", "java-runtime-epsilon", &[("bin/java", b"JAVA")]);
        let dir = tmp("drop");
        drop(run(&web, &dir).unwrap());
        assert!(!dir.join("java-runtime-epsilon").exists());
        fs::create_dir_all(dir.join("java-runtime-epsilon")).unwrap();
        drop(run(&web, &dir).unwrap());
        assert!(dir.join("java-runtime-epsilon").exists(), "a runtime that existed before must stay");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsafe_paths_and_links_are_refused() {
        assert!(relative("../x").is_err());
        assert!(relative("/etc/passwd").is_err());
        assert!(relative("a\\b").is_err());
        assert!(relative("bin/java").is_ok());
        assert!(link_stays_inside(Path::new("bin/x"), "../lib/y"));
        assert!(!link_stays_inside(Path::new("bin/x"), "../../y"));
        assert!(!link_stays_inside(Path::new("x"), "/etc/passwd"));
    }

    #[test]
    fn cancel_stops_the_download() {
        let web = fake("linux", "java-runtime-epsilon", &[("bin/java", b"JAVA")]);
        let dir = tmp("cancel");
        let fetch = |u: &str| web.get(u).cloned().ok_or_else(|| format!("404 {u}"));
        let err = install_for("linux", "java-runtime-epsilon", &dir, 1, &fetch, &AtomicBool::new(true), &|_| {}).unwrap_err();
        assert_eq!(err, CANCELLED);
        assert!(!dir.join("java-runtime-epsilon").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn components_and_platforms_are_known() {
        assert_eq!(component_for(25), Some("java-runtime-epsilon"));
        assert_eq!(component_for(3), None);
        assert!(platform().is_some());
    }
}
