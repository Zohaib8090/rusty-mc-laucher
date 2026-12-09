//! `with-temp-java <runtime-dir> <java-major> -- <command...>`
//!
//! Fetches Mojang's Java into `<runtime-dir>`, runs the command with `JAVA_HOME` set to it, and
//! removes the runtime again, whatever the command's result. The command's exit code is passed on.

use std::process::Command;
use std::sync::atomic::AtomicBool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(dir), Some(major), Some("--")) = (args.first(), args.get(1), args.get(2).map(String::as_str)) else {
        eprintln!("usage: with-temp-java <runtime-dir> <java-major> -- <command...>");
        std::process::exit(2);
    };
    let Some(cmd) = args.get(3..).filter(|c| !c.is_empty()) else {
        eprintln!("no command given");
        std::process::exit(2);
    };
    let component = major.parse().ok().and_then(mc_java_runtime::component_for).unwrap_or_else(|| {
        eprintln!("no Mojang Java for major {major}");
        std::process::exit(2);
    });
    let log = |m: String| eprintln!("{m}");
    let mut java = mc_java_runtime::install(component, dir.as_ref(), 8, &mc_java_runtime::http_fetch, &AtomicBool::new(false), &log)
        .unwrap_or_else(|e| {
            eprintln!("could not get Java: {e}");
            std::process::exit(3);
        });
    eprintln!("Java home: {}", java.home.display());
    let status = Command::new(&cmd[0]).args(&cmd[1..]).env("JAVA_HOME", &java.home).status();
    match java.remove() {
        Ok(()) => eprintln!("Java removed again."),
        Err(e) => eprintln!("could not remove Java: {e}"),
    }
    std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(1));
}
