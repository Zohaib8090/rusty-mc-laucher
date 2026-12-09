//! Headless check: downloads and verifies a vanilla version, then prints the launch
//! command. It does NOT start the game.
//!
//! Usage: cargo run -p mc-core --example install_vanilla -- <data_dir> <version_id>

use std::path::PathBuf;

use mc_core::vanilla::{build_launch_command, install_version, required_java_major, resolve_java};
use mc_core::{LaunchOptions, MojangEndpoints, Platform, UreqFetcher};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().expect("usage: install_vanilla <data_dir> <version_id>"));
    let version_id = args.next().expect("usage: install_vanilla <data_dir> <version_id>");
    let platform = Platform::host();
    let mut java = None;
    let installed = install_version(
        &UreqFetcher::new(),
        &MojangEndpoints::default(),
        &root,
        &version_id,
        &platform,
        &mut |step| println!("{step}"),
        &mut |version| {
            let path = resolve_java(required_java_major(version))?;
            println!("Java found: {}", path.display());
            java = Some(path);
            Ok(())
        },
    )
    .expect("install failed");
    println!(
        "Verified. downloaded={} cached={} libraries={} natives={}",
        installed.stats.downloaded,
        installed.stats.cached,
        installed.library_jars.len(),
        installed.natives_dir.display()
    );
    let opts = LaunchOptions {
        username: "Player".into(),
        uuid: "00000000-0000-0000-0000-000000000000".into(),
        game_dir: root.join("game"),
        memory_mb: 2048,
        launcher_name: "rusty-launcher".into(),
        launcher_version: env!("CARGO_PKG_VERSION").into(),
    };
    let cmd = build_launch_command(&installed, java.as_deref().expect("java"), &opts, &platform);
    println!("Command (NOT started): {} {}", cmd.java.display(), cmd.args.join(" "));
}
