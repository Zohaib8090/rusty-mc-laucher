//! Vanilla Minecraft Java Edition: version JSON, OS/feature rules, verified
//! downloads (client, libraries, natives, assets), Java checks, and the
//! launch command. No UI and no Microsoft login.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;

use serde::Deserialize;

use crate::net::{ensure_file, Fetch, FileStatus};
use crate::{detect_java_executable, LauncherCoreError, VersionManifest};

/// Mojang's public version manifest.
pub const MOJANG_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
/// Base URL for library jars that lack an explicit download URL.
pub const MOJANG_LIBRARIES_BASE: &str = "https://libraries.minecraft.net/";
/// Base URL for asset objects, addressed by SHA-1.
pub const MOJANG_ASSETS_BASE: &str = "https://resources.download.minecraft.net/";

/// Java major version assumed when a version JSON has no `javaVersion` (old releases).
const DEFAULT_JAVA_MAJOR: u32 = 8;

/// Injectable download endpoints. Production uses Mojang's; tests can point elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MojangEndpoints {
    pub manifest_url: String,
    pub libraries_base: String,
    pub assets_base: String,
}

impl Default for MojangEndpoints {
    fn default() -> Self {
        Self {
            manifest_url: MOJANG_MANIFEST_URL.to_string(),
            libraries_base: MOJANG_LIBRARIES_BASE.to_string(),
            assets_base: MOJANG_ASSETS_BASE.to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Version JSON
// ---------------------------------------------------------------------------

/// A downloadable file: URL plus optional SHA-1 and size.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FileRef {
    #[serde(default)]
    pub path: Option<String>,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Downloads {
    #[serde(default)]
    pub client: Option<FileRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct JavaVersion {
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

/// OS condition inside a rule. `version` (regex on OS version) is not checked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

/// An allow/disallow rule from a version JSON.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: HashMap<String, bool>,
}

/// A value that is either one string or a list of strings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn to_vec(&self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s.clone()],
            OneOrMany::Many(v) => v.clone(),
        }
    }
}

/// One entry of `arguments.game` or `arguments.jvm`: a plain string or a rule-guarded value.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ArgEntry {
    Plain(String),
    Conditional { rules: Vec<Rule>, value: OneOrMany },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<ArgEntry>,
    #[serde(default)]
    pub jvm: Vec<ArgEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<FileRef>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, FileRef>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub extract: Option<Extract>,
}

/// Parsed Mojang version JSON (for example `1.20.1.json`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    pub main_class: String,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    /// Pre-1.13 argument string (`--username ${auth_player_name} ...`).
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub downloads: Option<Downloads>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
}

impl VersionJson {
    /// Parses a Mojang version JSON document.
    pub fn from_json(json: &str) -> Result<Self, LauncherCoreError> {
        Ok(serde_json::from_str(json)?)
    }
}

/// Java major version a version needs (8 when the JSON does not say).
pub fn required_java_major(version: &VersionJson) -> u32 {
    version
        .java_version
        .as_ref()
        .map(|j| j.major_version)
        .unwrap_or(DEFAULT_JAVA_MAJOR)
}

/// Asset index (`assets/indexes/<id>.json`): object path -> SHA-1 + size.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AssetIndex {
    #[serde(default)]
    pub objects: BTreeMap<String, AssetObject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

// ---------------------------------------------------------------------------
// Rules and platform
// ---------------------------------------------------------------------------

/// Feature flags (for example `is_demo_user`). Unset flags count as `false`.
pub type Features = HashMap<String, bool>;

/// The OS and CPU a rule is checked against, using Mojang's names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    /// `linux`, `windows`, `osx`, or `unknown`.
    pub os: &'static str,
    /// Rust's arch name, e.g. `x86_64` or `aarch64`.
    pub arch: &'static str,
}

impl Platform {
    /// The machine this code is running on.
    pub fn host() -> Self {
        let os = match std::env::consts::OS {
            "linux" => "linux",
            "windows" => "windows",
            "macos" => "osx",
            _ => "unknown",
        };
        Self {
            os,
            arch: std::env::consts::ARCH,
        }
    }

    pub fn is_windows(&self) -> bool {
        self.os == "windows"
    }

    /// `64` or `32`, used for `${arch}` in native classifier names.
    fn bits(&self) -> &'static str {
        if self.arch.ends_with("64") || self.arch == "aarch64" {
            "64"
        } else {
            "32"
        }
    }
}

impl Rule {
    fn applies(&self, platform: &Platform, features: &Features) -> bool {
        if let Some(os) = &self.os {
            if let Some(name) = &os.name {
                if name != platform.os {
                    return false;
                }
            }
            if let Some(arch) = &os.arch {
                if arch != platform.arch {
                    return false;
                }
            }
        }
        self.features
            .iter()
            .all(|(key, wanted)| features.get(key).copied().unwrap_or(false) == *wanted)
    }
}

/// Mojang rule semantics: no rules means allowed; otherwise start disallowed and
/// let each matching rule set the result, so the last matching rule wins.
pub fn rules_allow(rules: &[Rule], platform: &Platform, features: &Features) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules.iter().filter(|r| r.applies(platform, features)) {
        allowed = rule.action == "allow";
    }
    allowed
}

/// Converts a Maven coordinate (`group:artifact:version[:classifier][@ext]`) to its repo path.
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let file = match parts.get(3) {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!("{}/{artifact}/{version}/{file}", group.replace('.', "/")))
}

/// Maven classifier of a coordinate (the part after the version), if any.
fn maven_classifier(name: &str) -> Option<&str> {
    let coords = name.split('@').next().unwrap_or(name);
    coords.split(':').nth(3)
}

/// One file a library needs on this platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFile {
    /// Path relative to the `libraries/` folder.
    pub path: String,
    pub url: String,
    pub sha1: Option<String>,
    /// True for native jars: extracted to the natives folder instead of the classpath.
    pub is_native: bool,
    /// Path prefixes to skip when extracting natives.
    pub exclude: Vec<String>,
}

/// Works out which file (if any) a library needs on `platform`.
/// Returns `None` when the rules disallow it or it has no file for this OS.
pub fn library_file(
    lib: &Library,
    platform: &Platform,
    features: &Features,
    libraries_base: &str,
) -> Option<LibraryFile> {
    if !rules_allow(&lib.rules, platform, features) {
        return None;
    }
    let exclude = lib
        .extract
        .as_ref()
        .map(|e| e.exclude.clone())
        .unwrap_or_default();

    // Legacy natives: a `natives` map picks a classifier per OS (with ${arch} filled in).
    if let Some(natives) = &lib.natives {
        let key = natives.get(platform.os)?;
        let classifier = key.replace("${arch}", platform.bits());
        let file = lib
            .downloads
            .as_ref()?
            .classifiers
            .as_ref()?
            .get(&classifier)?;
        let path = file.path.clone().or_else(|| maven_path(&lib.name))?;
        return Some(LibraryFile {
            path,
            url: file.url.clone(),
            sha1: file.sha1.clone(),
            is_native: true,
            exclude,
        });
    }

    // Modern: a plain artifact. Natives are separate libraries named `...:natives-<os>`.
    let file = match lib.downloads.as_ref().and_then(|d| d.artifact.clone()) {
        Some(file) => file,
        None => {
            // Very old entries have only a Maven name; the file lives under the libraries base.
            let path = maven_path(&lib.name)?;
            FileRef {
                url: join_url(libraries_base, &path),
                path: Some(path),
                sha1: None,
                size: None,
            }
        }
    };
    let path = file.path.clone().or_else(|| maven_path(&lib.name))?;
    let is_native = maven_classifier(&lib.name).is_some_and(|c| c.starts_with("natives-"));
    Some(LibraryFile {
        path,
        url: file.url,
        sha1: file.sha1,
        is_native,
        exclude,
    })
}

/// Evaluates argument entries for `platform`/`features`, flattening rule-guarded values.
pub fn evaluate_arguments(entries: &[ArgEntry], platform: &Platform, features: &Features) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            ArgEntry::Plain(s) => out.push(s.clone()),
            ArgEntry::Conditional { rules, value } => {
                if rules_allow(rules, platform, features) {
                    out.extend(value.to_vec());
                }
            }
        }
    }
    out
}

/// Replaces `${name}` placeholders with values from `vars`. Unknown placeholders stay as written.
pub fn template(input: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => {
                        out.push_str("${");
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

fn join_url(base: &str, relative: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), relative)
}

// ---------------------------------------------------------------------------
// Install (download + verify + extract natives)
// ---------------------------------------------------------------------------

/// Counts of files fetched versus reused during an install.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InstallStats {
    pub downloaded: usize,
    pub cached: usize,
}

impl InstallStats {
    fn record(&mut self, status: FileStatus) {
        match status {
            FileStatus::Downloaded => self.downloaded += 1,
            FileStatus::Cached => self.cached += 1,
        }
    }
}

/// Everything needed to build a launch command for an installed version.
#[derive(Debug, Clone)]
pub struct InstalledVersion {
    pub version: VersionJson,
    pub client_jar: PathBuf,
    /// Classpath libraries, excluding the client jar and native jars.
    pub library_jars: Vec<PathBuf>,
    pub natives_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub stats: InstallStats,
}

/// Downloads and verifies everything `version_id` needs under `root`.
///
/// Layout under `root`: `versions/<id>/`, `libraries/`, `natives/<id>/`, `assets/`.
/// Files that already match their SHA-1 are reused. `check` runs right after the
/// version JSON is read, before any large download, so a missing Java fails fast.
pub fn install_version(
    fetch: &dyn Fetch,
    endpoints: &MojangEndpoints,
    root: &Path,
    version_id: &str,
    platform: &Platform,
    progress: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(&VersionJson) -> Result<(), LauncherCoreError>,
) -> Result<InstalledVersion, LauncherCoreError> {
    let mut stats = InstallStats::default();

    progress("Looking up the version in Mojang's manifest");
    let manifest_bytes = fetch.fetch(&endpoints.manifest_url)?;
    let manifest = VersionManifest::from_json(&String::from_utf8_lossy(&manifest_bytes))?;
    let entry = manifest
        .find(version_id)
        .ok_or_else(|| LauncherCoreError::UnknownVersion(version_id.to_string()))?;

    let version_dir = root.join("versions").join(version_id);
    let json_path = version_dir.join(format!("{version_id}.json"));
    stats.record(ensure_file(fetch, &entry.url, &json_path, Some(&entry.sha1))?);
    let version = VersionJson::from_json(&fs::read_to_string(&json_path)?)?;

    check(&version)?;

    let client = version
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .ok_or_else(|| LauncherCoreError::Unsupported("the version has no client.jar entry".into()))?;
    let client_jar = version_dir.join(format!("{version_id}.jar"));
    progress("Downloading the game (client.jar)");
    stats.record(ensure_file(fetch, &client.url, &client_jar, client.sha1.as_deref())?);

    let libraries_dir = root.join("libraries");
    let natives_dir = root.join("natives").join(version_id);
    fs::create_dir_all(&natives_dir)?;
    let features = Features::new();
    let mut library_jars = Vec::new();
    let total_libs = version.libraries.len();
    for (index, lib) in version.libraries.iter().enumerate() {
        let Some(file) = library_file(lib, platform, &features, &endpoints.libraries_base) else {
            continue;
        };
        progress(&format!("Libraries {}/{}", index + 1, total_libs));
        let local = libraries_dir.join(&file.path);
        stats.record(ensure_file(fetch, &file.url, &local, file.sha1.as_deref())?);
        if file.is_native {
            extract_natives(&local, &natives_dir, &file.exclude)?;
        } else {
            library_jars.push(local);
        }
    }

    let index_ref = version
        .asset_index
        .as_ref()
        .ok_or_else(|| LauncherCoreError::Unsupported("the version has no asset index".into()))?;
    let assets_dir = root.join("assets");
    let index_path = assets_dir.join("indexes").join(format!("{}.json", index_ref.id));
    progress("Downloading the asset index");
    stats.record(ensure_file(
        fetch,
        &index_ref.url,
        &index_path,
        index_ref.sha1.as_deref(),
    )?);
    let index: AssetIndex = serde_json::from_str(&fs::read_to_string(&index_path)?)?;

    let total_objects = index.objects.len();
    for (position, object) in index.objects.values().enumerate() {
        let prefix = object
            .hash
            .get(..2)
            .ok_or_else(|| LauncherCoreError::Unsupported(format!("bad asset hash '{}'", object.hash)))?;
        let url = join_url(&endpoints.assets_base, &format!("{prefix}/{}", object.hash));
        let path = assets_dir.join("objects").join(prefix).join(&object.hash);
        stats.record(ensure_file(fetch, &url, &path, Some(&object.hash))?);
        let done = position + 1;
        if done % 100 == 0 || done == total_objects {
            progress(&format!("Assets {done}/{total_objects}"));
        }
    }

    Ok(InstalledVersion {
        version,
        client_jar,
        library_jars,
        natives_dir,
        assets_dir,
        stats,
    })
}

/// Extracts a native jar into `dest`, skipping `META-INF/` and any `exclude` prefixes.
/// Files are flattened into `dest` by their file name.
fn extract_natives(jar: &Path, dest: &Path, exclude: &[String]) -> Result<(), LauncherCoreError> {
    let file = File::open(jar)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().to_string();
        if entry.is_dir()
            || name.starts_with("META-INF/")
            || exclude.iter().any(|prefix| name.starts_with(prefix.as_str()))
        {
            continue;
        }
        let Some(file_name) = Path::new(&name).file_name() else {
            continue;
        };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        fs::write(dest.join(file_name), bytes)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Java
// ---------------------------------------------------------------------------

/// Reads the major version from `java -version` output (e.g. `"21.0.2"` -> 21, `"1.8.0_392"` -> 8).
pub fn parse_java_major(output: &str) -> Option<u32> {
    let start = output.find('"')? + 1;
    let rest = &output[start..];
    let end = rest.find('"')?;
    let version = &rest[..end];
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

/// Fails with a friendly error when `found` is older than `required`.
pub fn check_java_version(found: u32, required: u32) -> Result<(), LauncherCoreError> {
    if found >= required {
        Ok(())
    } else {
        Err(LauncherCoreError::JavaTooOld { found, required })
    }
}

/// Runs `java -version` and returns its major version.
pub fn probe_java(java: &Path) -> Result<u32, LauncherCoreError> {
    let output = Command::new(java)
        .arg("-version")
        .output()
        .map_err(|e| LauncherCoreError::JavaCheckFailed(format!("{}: {e}", java.display())))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    parse_java_major(&text).ok_or_else(|| {
        LauncherCoreError::JavaCheckFailed(format!("could not read the version from {}", java.display()))
    })
}

/// Finds Java (from `JAVA_HOME` or `PATH`) and checks it is at least `required`.
/// Does not download a runtime.
pub fn resolve_java(required: u32) -> Result<PathBuf, LauncherCoreError> {
    let java = detect_java_executable().ok_or(LauncherCoreError::JavaMissing { required })?;
    let found = probe_java(&java)?;
    check_java_version(found, required)?;
    Ok(java)
}

// ---------------------------------------------------------------------------
// Launch command
// ---------------------------------------------------------------------------

/// Player and environment settings for one launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOptions {
    pub username: String,
    pub uuid: String,
    pub game_dir: PathBuf,
    pub memory_mb: u32,
    pub launcher_name: String,
    pub launcher_version: String,
}

/// A ready-to-spawn command. Arguments are passed directly, never through a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub java: PathBuf,
    pub args: Vec<String>,
    pub working_dir: PathBuf,
}

/// Builds the Java command line for an installed version.
pub fn build_launch_command(
    installed: &InstalledVersion,
    java: &Path,
    opts: &LaunchOptions,
    platform: &Platform,
) -> LaunchCommand {
    let features = Features::new();
    let separator = if platform.is_windows() { ";" } else { ":" };
    let mut classpath_items: Vec<String> = installed
        .library_jars
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    classpath_items.push(installed.client_jar.display().to_string());
    let classpath = classpath_items.join(separator);

    let version = &installed.version;
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", opts.username.clone());
    vars.insert("version_name", version.id.clone());
    vars.insert("game_directory", opts.game_dir.display().to_string());
    vars.insert("assets_root", installed.assets_dir.display().to_string());
    vars.insert(
        "assets_index_name",
        version
            .asset_index
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_default(),
    );
    vars.insert("auth_uuid", opts.uuid.clone());
    // Offline mode: no Microsoft token, so the game gets a placeholder.
    vars.insert("auth_access_token", "0".to_string());
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", String::new());
    vars.insert("user_type", "legacy".to_string());
    vars.insert(
        "version_type",
        version.kind.clone().unwrap_or_else(|| "release".to_string()),
    );
    vars.insert("natives_directory", installed.natives_dir.display().to_string());
    vars.insert("launcher_name", opts.launcher_name.clone());
    vars.insert("launcher_version", opts.launcher_version.clone());
    vars.insert("classpath", classpath);

    let mut jvm: Vec<String> = match &version.arguments {
        Some(args) => evaluate_arguments(&args.jvm, platform, &features),
        None => vec![
            "-Djava.library.path=${natives_directory}".to_string(),
            "-Dminecraft.launcher.brand=${launcher_name}".to_string(),
            "-Dminecraft.launcher.version=${launcher_version}".to_string(),
        ],
    };
    if !jvm.iter().any(|a| a.contains("${classpath}")) {
        jvm.push("-cp".to_string());
        jvm.push("${classpath}".to_string());
    }

    let game: Vec<String> = match &version.arguments {
        Some(args) => evaluate_arguments(&args.game, platform, &features),
        None => version
            .minecraft_arguments
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .map(String::from)
            .collect(),
    };

    let mut args = vec![format!("-Xmx{}M", opts.memory_mb)];
    args.extend(jvm.iter().map(|a| template(a, &vars)));
    args.push(version.main_class.clone());
    args.extend(game.iter().map(|a| template(a, &vars)));

    LaunchCommand {
        java: java.to_path_buf(),
        args,
        working_dir: opts.game_dir.clone(),
    }
}

// ---------------------------------------------------------------------------
// Process spawn and console capture
// ---------------------------------------------------------------------------

/// Which output stream a console line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogStream {
    Stdout,
    Stderr,
}

/// Starts the process and forwards each stdout/stderr line to `on_line`
/// from background threads. Returns the child so the caller can wait on it.
pub fn spawn_game<F>(cmd: &LaunchCommand, on_line: F) -> Result<Child, LauncherCoreError>
where
    F: Fn(LogStream, String) + Send + Sync + 'static,
{
    let mut child = Command::new(&cmd.java)
        .args(&cmd.args)
        .current_dir(&cmd.working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let sink = Arc::new(on_line);
    if let Some(stdout) = child.stdout.take() {
        spawn_reader(stdout, LogStream::Stdout, Arc::clone(&sink));
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_reader(stderr, LogStream::Stderr, sink);
    }
    Ok(child)
}

fn spawn_reader<R, F>(reader: R, stream: LogStream, sink: Arc<F>)
where
    R: Read + Send + 'static,
    F: Fn(LogStream, String) + Send + Sync + 'static,
{
    thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            match line {
                Ok(text) => sink(stream, text),
                Err(_) => break,
            }
        }
    });
}

/// Full flow for one vanilla launch: fetch and verify files, check Java (before the
/// big downloads), build the command, create the game folder, and spawn the game.
///
/// `progress` receives short status messages. `on_line` receives console output.
pub fn launch_vanilla<F>(
    fetch: &dyn Fetch,
    endpoints: &MojangEndpoints,
    root: &Path,
    version_id: &str,
    opts: &LaunchOptions,
    progress: &mut dyn FnMut(&str),
    on_line: F,
) -> Result<Child, LauncherCoreError>
where
    F: Fn(LogStream, String) + Send + Sync + 'static,
{
    let platform = Platform::host();
    let mut java_path: Option<PathBuf> = None;
    let installed = install_version(fetch, endpoints, root, version_id, &platform, &mut *progress, &mut |version| {
        java_path = Some(resolve_java(required_java_major(version))?);
        Ok(())
    })?;
    let java = java_path.ok_or_else(|| LauncherCoreError::Unsupported("Java was not checked".into()))?;
    fs::create_dir_all(&opts.game_dir)?;
    let cmd = build_launch_command(&installed, &java, opts, &platform);
    progress("Starting Minecraft");
    spawn_game(&cmd, on_line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    use crate::sha1_hex;

    fn linux() -> Platform {
        Platform {
            os: "linux",
            arch: "x86_64",
        }
    }

    fn windows() -> Platform {
        Platform {
            os: "windows",
            arch: "x86_64",
        }
    }

    /// Serves fixed bytes by URL and records every request, so tests can prove what was fetched.
    struct FixtureFetch {
        files: HashMap<String, Vec<u8>>,
        requests: RefCell<Vec<String>>,
    }

    impl FixtureFetch {
        fn new(files: HashMap<String, Vec<u8>>) -> Self {
            Self {
                files,
                requests: RefCell::new(Vec::new()),
            }
        }

        fn request_count(&self) -> usize {
            self.requests.borrow().len()
        }
    }

    impl Fetch for FixtureFetch {
        fn fetch(&self, url: &str) -> Result<Vec<u8>, LauncherCoreError> {
            self.requests.borrow_mut().push(url.to_string());
            self.files
                .get(url)
                .cloned()
                .ok_or_else(|| LauncherCoreError::Http(format!("no fixture for {url}")))
        }
    }

    const BASE: &str = "https://fixtures.test";

    fn endpoints() -> MojangEndpoints {
        MojangEndpoints {
            manifest_url: format!("{BASE}/manifest.json"),
            libraries_base: format!("{BASE}/libraries/"),
            assets_base: format!("{BASE}/assets/"),
        }
    }

    fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default();
            for (name, data) in entries {
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buf.into_inner()
    }

    /// Builds a complete fixture world: manifest, version JSON, client, libs, natives, assets.
    fn fixture_files() -> HashMap<String, Vec<u8>> {
        let client = b"fake client jar".to_vec();
        let lib = b"fake library jar".to_vec();
        let natives = zip_bytes(&[
            ("liblwjgl.so", b"native lib"),
            ("META-INF/MANIFEST.MF", b"manifest"),
        ]);
        let win_lib = b"windows only".to_vec();
        let hello = b"hello".to_vec();
        let hello_hash = sha1_hex(&hello);
        let index = format!(
            r#"{{"objects": {{"minecraft/hello.txt": {{"hash": "{hello_hash}", "size": 5}}}}}}"#
        );
        let index_bytes = index.into_bytes();
        let version = format!(
            r#"{{
  "id": "test-1.0",
  "mainClass": "net.minecraft.client.main.Main",
  "type": "release",
  "assetIndex": {{"id": "test-idx", "url": "{BASE}/index.json", "sha1": "{index_sha}"}},
  "downloads": {{"client": {{"url": "{BASE}/client.jar", "sha1": "{client_sha}", "size": 15}}}},
  "libraries": [
    {{"name": "com.example:lib:1.0", "downloads": {{"artifact": {{"path": "com/example/lib/1.0/lib-1.0.jar", "url": "{BASE}/lib.jar", "sha1": "{lib_sha}"}}}}}},
    {{"name": "org.lwjgl:lwjgl:3.3.1:natives-linux", "downloads": {{"artifact": {{"path": "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-linux.jar", "url": "{BASE}/natives.jar", "sha1": "{natives_sha}"}}}}, "rules": [{{"action": "allow", "os": {{"name": "linux"}}}}]}},
    {{"name": "com.example:winonly:1.0", "downloads": {{"artifact": {{"path": "com/example/winonly/1.0/winonly-1.0.jar", "url": "{BASE}/winonly.jar", "sha1": "{win_sha}"}}}}, "rules": [{{"action": "allow", "os": {{"name": "windows"}}}}]}}
  ],
  "arguments": {{
    "game": ["--username", "${{auth_player_name}}", {{"rules": [{{"action": "allow", "features": {{"is_demo_user": true}}}}], "value": "--demo"}}, "--version", "${{version_name}}", "--gameDir", "${{game_directory}}", "--assetsDir", "${{assets_root}}", "--assetIndex", "${{assets_index_name}}", "--uuid", "${{auth_uuid}}", "--accessToken", "${{auth_access_token}}", "--userType", "${{user_type}}", "--versionType", "${{version_type}}"],
    "jvm": [{{"rules": [{{"action": "allow", "os": {{"name": "windows"}}}}], "value": "-XX:HeapDumpPath=ignored"}}, "-Djava.library.path=${{natives_directory}}", "-cp", "${{classpath}}"]
  }},
  "javaVersion": {{"component": "java-runtime-delta", "majorVersion": 17}}
}}"#,
            index_sha = sha1_hex(&index_bytes),
            client_sha = sha1_hex(&client),
            lib_sha = sha1_hex(&lib),
            natives_sha = sha1_hex(&natives),
            win_sha = sha1_hex(&win_lib),
        );
        let version_bytes = version.into_bytes();
        let manifest = format!(
            r#"{{"latest": {{"release": "test-1.0", "snapshot": "test-1.0"}}, "versions": [{{"id": "test-1.0", "type": "release", "url": "{BASE}/version.json", "sha1": "{ver_sha}"}}]}}"#,
            ver_sha = sha1_hex(&version_bytes)
        );

        let mut files = HashMap::new();
        files.insert(format!("{BASE}/manifest.json"), manifest.into_bytes());
        files.insert(format!("{BASE}/version.json"), version_bytes);
        files.insert(format!("{BASE}/client.jar"), client);
        files.insert(format!("{BASE}/lib.jar"), lib);
        files.insert(format!("{BASE}/natives.jar"), natives);
        files.insert(format!("{BASE}/winonly.jar"), win_lib);
        files.insert(format!("{BASE}/index.json"), index_bytes);
        files.insert(
            format!("{BASE}/assets/{}/{hello_hash}", &hello_hash[..2]),
            hello,
        );
        files
    }

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rusty-mc-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn no_check(_: &VersionJson) -> Result<(), LauncherCoreError> {
        Ok(())
    }

    #[test]
    fn template_fills_known_and_keeps_unknown_placeholders() {
        let mut vars = HashMap::new();
        vars.insert("a", "one".to_string());
        vars.insert("b", "two".to_string());
        assert_eq!(template("${a}-${b}-${c}", &vars), "one-two-${c}");
        assert_eq!(template("no placeholders", &vars), "no placeholders");
        assert_eq!(template("open ${a", &vars), "open ${a");
    }

    #[test]
    fn rules_follow_os_feature_and_last_match_semantics() {
        let none = Features::new();
        // No rules: allowed.
        assert!(rules_allow(&[], &linux(), &none));

        let linux_only = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule { name: Some("linux".into()), arch: None }),
            features: HashMap::new(),
        }];
        assert!(rules_allow(&linux_only, &linux(), &none));
        assert!(!rules_allow(&linux_only, &windows(), &none));

        // Allow everything, then disallow windows: last matching rule wins.
        let allow_then_block_windows = vec![
            Rule { action: "allow".into(), os: None, features: HashMap::new() },
            Rule {
                action: "disallow".into(),
                os: Some(OsRule { name: Some("windows".into()), arch: None }),
                features: HashMap::new(),
            },
        ];
        assert!(rules_allow(&allow_then_block_windows, &linux(), &none));
        assert!(!rules_allow(&allow_then_block_windows, &windows(), &none));

        // Demo-only feature: off by default, so an allow rule for it does not apply.
        let demo = vec![Rule {
            action: "allow".into(),
            os: None,
            features: HashMap::from([("is_demo_user".to_string(), true)]),
        }];
        assert!(!rules_allow(&demo, &linux(), &none));
        let demo_on = Features::from([("is_demo_user".to_string(), true)]);
        assert!(rules_allow(&demo, &linux(), &demo_on));
    }

    #[test]
    fn maven_names_map_to_repo_paths() {
        assert_eq!(
            maven_path("com.example:lib:1.0").as_deref(),
            Some("com/example/lib/1.0/lib-1.0.jar")
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.1:natives-linux").as_deref(),
            Some("org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-linux.jar")
        );
        assert_eq!(maven_path("bad"), None);
    }

    #[test]
    fn legacy_natives_map_selects_classifier_with_arch() {
        let lib: Library = serde_json::from_str(
            r#"{
                "name": "org.lwjgl:lwjgl-platform:2.9.4",
                "downloads": {"classifiers": {
                    "natives-linux": {"path": "p/natives-linux.jar", "url": "https://x/linux.jar", "sha1": "aa"},
                    "natives-windows-64": {"path": "p/natives-windows-64.jar", "url": "https://x/win64.jar", "sha1": "bb"}
                }},
                "natives": {"linux": "natives-linux", "windows": "natives-windows-${arch}"},
                "extract": {"exclude": ["META-INF/"]}
            }"#,
        )
        .unwrap();
        let file = library_file(&lib, &linux(), &Features::new(), MOJANG_LIBRARIES_BASE).unwrap();
        assert!(file.is_native);
        assert_eq!(file.url, "https://x/linux.jar");
        assert_eq!(file.exclude, vec!["META-INF/".to_string()]);

        let win = library_file(&lib, &windows(), &Features::new(), MOJANG_LIBRARIES_BASE).unwrap();
        assert_eq!(win.url, "https://x/win64.jar");

        let mac = Platform { os: "osx", arch: "aarch64" };
        assert!(library_file(&lib, &mac, &Features::new(), MOJANG_LIBRARIES_BASE).is_none());
    }

    #[test]
    fn modern_library_rules_pick_only_matching_os() {
        let winonly: Library = serde_json::from_str(
            r#"{"name": "a:b:1", "downloads": {"artifact": {"path": "a/b/1/b-1.jar", "url": "https://x/b.jar", "sha1": "cc"}},
                "rules": [{"action": "allow", "os": {"name": "windows"}}]}"#,
        )
        .unwrap();
        assert!(library_file(&winonly, &linux(), &Features::new(), MOJANG_LIBRARIES_BASE).is_none());
        assert!(library_file(&winonly, &windows(), &Features::new(), MOJANG_LIBRARIES_BASE).is_some());
    }

    #[test]
    fn parses_java_major_from_version_banners() {
        assert_eq!(parse_java_major("openjdk version \"21.0.2\" 2024-01-16"), Some(21));
        assert_eq!(parse_java_major("java version \"1.8.0_392\""), Some(8));
        assert_eq!(parse_java_major("openjdk version \"17\" 2021-09-14"), Some(17));
        assert_eq!(parse_java_major("openjdk version \"22-ea\""), Some(22));
        assert_eq!(parse_java_major("no version here"), None);
    }

    #[test]
    fn friendly_error_when_java_is_too_old() {
        assert!(check_java_version(21, 17).is_ok());
        let err = check_java_version(8, 17).unwrap_err();
        assert!(matches!(err, LauncherCoreError::JavaTooOld { found: 8, required: 17 }));
        assert!(err.to_string().contains("needs Java 17"));
    }

    #[test]
    fn sha1_matches_known_vector() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn ensure_file_skips_valid_and_redownloads_corrupt() {
        let root = temp_root("ensure");
        let path = root.join("f.bin");
        let good = b"good bytes";
        let sha = sha1_hex(good);
        let fetch = FixtureFetch::new(HashMap::from([(format!("{BASE}/f"), good.to_vec())]));

        assert_eq!(ensure_file(&fetch, &format!("{BASE}/f"), &path, Some(&sha)).unwrap(), FileStatus::Downloaded);
        assert_eq!(fetch.request_count(), 1);

        // Valid file on disk: skipped, no request.
        assert_eq!(ensure_file(&fetch, &format!("{BASE}/f"), &path, Some(&sha)).unwrap(), FileStatus::Cached);
        assert_eq!(fetch.request_count(), 1);

        // Corrupted file on disk: downloaded again and fixed.
        fs::write(&path, b"damaged").unwrap();
        assert_eq!(ensure_file(&fetch, &format!("{BASE}/f"), &path, Some(&sha)).unwrap(), FileStatus::Downloaded);
        assert_eq!(fs::read(&path).unwrap(), good);
        assert_eq!(fetch.request_count(), 2);
    }

    #[test]
    fn bad_download_is_rejected_and_leaves_no_file() {
        let root = temp_root("badhash");
        let path = root.join("sub").join("f.bin");
        let fetch = FixtureFetch::new(HashMap::from([(format!("{BASE}/f"), b"tampered".to_vec())]));
        let wanted = sha1_hex(b"expected");
        let err = ensure_file(&fetch, &format!("{BASE}/f"), &path, Some(&wanted)).unwrap_err();
        assert!(matches!(err, LauncherCoreError::HashMismatch { .. }));
        assert!(!path.exists());
        assert!(!crate::net::partial_path(&path).exists());
    }

    #[test]
    fn install_downloads_then_second_run_reuses_everything() {
        let root = temp_root("install");
        let fetch = FixtureFetch::new(fixture_files());
        let mut lines = Vec::new();
        let first = install_version(&fetch, &endpoints(), &root, "test-1.0", &linux(), &mut |m| lines.push(m.to_string()), &mut no_check).unwrap();
        // manifest + version json + client + lib + natives + index + 1 asset
        assert_eq!(first.stats, InstallStats { downloaded: 6, cached: 0 });
        assert!(first.client_jar.is_file());
        assert_eq!(first.library_jars.len(), 1, "winonly is skipped on linux and natives are not on the classpath");
        assert!(first.natives_dir.join("liblwjgl.so").is_file());
        assert!(!first.natives_dir.join("MANIFEST.MF").exists());

        let before = fetch.request_count();
        let second = install_version(&fetch, &endpoints(), &root, "test-1.0", &linux(), &mut |_| {}, &mut no_check).unwrap();
        assert_eq!(second.stats, InstallStats { downloaded: 0, cached: 6 });
        // Only the manifest is fetched again; everything else is already valid.
        assert_eq!(fetch.request_count() - before, 1);
    }

    #[test]
    fn java_check_runs_before_big_downloads() {
        let root = temp_root("javafirst");
        let fetch = FixtureFetch::new(fixture_files());
        let mut refuse = |v: &VersionJson| -> Result<(), LauncherCoreError> {
            assert_eq!(required_java_major(v), 17);
            Err(LauncherCoreError::JavaMissing { required: 17 })
        };
        let err = install_version(&fetch, &endpoints(), &root, "test-1.0", &linux(), &mut |_| {}, &mut refuse).unwrap_err();
        assert!(matches!(err, LauncherCoreError::JavaMissing { required: 17 }));
        assert!(!fetch.requests.borrow().iter().any(|u| u.ends_with("client.jar")));
    }

    #[test]
    fn unknown_version_is_reported() {
        let root = temp_root("unknown");
        let fetch = FixtureFetch::new(fixture_files());
        let err = install_version(&fetch, &endpoints(), &root, "9.9", &linux(), &mut |_| {}, &mut no_check).unwrap_err();
        assert!(matches!(err, LauncherCoreError::UnknownVersion(ref v) if v == "9.9"));
    }

    #[test]
    fn launch_command_uses_offline_identity_and_templates_all_args() {
        let root = temp_root("command");
        let fetch = FixtureFetch::new(fixture_files());
        let installed = install_version(&fetch, &endpoints(), &root, "test-1.0", &linux(), &mut |_| {}, &mut no_check).unwrap();
        let opts = LaunchOptions {
            username: "Zohaib".into(),
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            game_dir: root.join("game"),
            memory_mb: 2048,
            launcher_name: "rusty-launcher".into(),
            launcher_version: "0.1.0".into(),
        };
        let cmd = build_launch_command(&installed, Path::new("/usr/bin/java"), &opts, &linux());

        assert_eq!(cmd.java, Path::new("/usr/bin/java"));
        assert_eq!(cmd.args[0], "-Xmx2048M");
        assert!(cmd.args.contains(&"net.minecraft.client.main.Main".to_string()));
        let pair = |flag: &str, value: &str| {
            cmd.args.windows(2).any(|w| w[0] == flag && w[1] == value)
        };
        assert!(pair("--username", "Zohaib"));
        assert!(pair("--uuid", "11111111-2222-3333-4444-555555555555"));
        assert!(pair("--accessToken", "0"));
        assert!(pair("--assetIndex", "test-idx"));
        assert!(pair("--versionType", "release"));
        assert!(pair("--version", "test-1.0"));
        assert!(!cmd.args.contains(&"--demo".to_string()), "demo flag is off");
        assert!(!cmd.args.iter().any(|a| a.contains("${")), "no placeholder left unfilled: {:?}", cmd.args);
        let cp_index = cmd.args.iter().position(|a| a == "-cp").unwrap();
        let classpath = &cmd.args[cp_index + 1];
        assert!(classpath.contains("lib-1.0.jar"));
        assert!(classpath.contains("test-1.0.jar"));
        assert!(!classpath.contains("winonly"));
        assert!(!classpath.contains("natives"));
        let natives_arg = format!("-Djava.library.path={}", installed.natives_dir.display());
        assert!(cmd.args.contains(&natives_arg), "missing {natives_arg}");
    }

    #[test]
    fn legacy_minecraft_arguments_string_is_templated() {
        let version = VersionJson::from_json(
            r#"{"id": "old-1.7", "mainClass": "net.minecraft.client.Minecraft",
                "minecraftArguments": "--username ${auth_player_name} --version ${version_name} --accessToken ${auth_access_token}"}"#,
        )
        .unwrap();
        let installed = InstalledVersion {
            version,
            client_jar: PathBuf::from("/d/old.jar"),
            library_jars: vec![],
            natives_dir: PathBuf::from("/d/natives"),
            assets_dir: PathBuf::from("/d/assets"),
            stats: InstallStats::default(),
        };
        let opts = LaunchOptions {
            username: "Zohaib".into(),
            uuid: "u".into(),
            game_dir: PathBuf::from("/d/game"),
            memory_mb: 1024,
            launcher_name: "rusty-launcher".into(),
            launcher_version: "0.1.0".into(),
        };
        let cmd = build_launch_command(&installed, Path::new("java"), &opts, &linux());
        let tail: Vec<&str> = cmd.args.iter().rev().take(6).rev().map(String::as_str).collect();
        assert_eq!(
            tail,
            vec!["--username", "Zohaib", "--version", "old-1.7", "--accessToken", "0"]
        );
        assert_eq!(required_java_major(&installed.version), 8);
    }

    #[cfg(unix)]
    #[test]
    fn spawn_captures_stdout_and_stderr_lines() {
        use std::sync::Mutex;
        let lines: Arc<Mutex<Vec<(LogStream, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        let cmd = LaunchCommand {
            java: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), "echo hello-out; echo hello-err 1>&2".into()],
            working_dir: std::env::temp_dir(),
        };
        let mut child = spawn_game(&cmd, move |stream, line| sink.lock().unwrap().push((stream, line))).unwrap();
        assert!(child.wait().unwrap().success());
        // Reader threads finish shortly after the process exits.
        for _ in 0..200 {
            if lines.lock().unwrap().len() == 2 {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        let got = lines.lock().unwrap().clone();
        assert!(got.contains(&(LogStream::Stdout, "hello-out".to_string())));
        assert!(got.contains(&(LogStream::Stderr, "hello-err".to_string())));
    }
}
