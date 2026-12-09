//! `prepare-game <root> <data-dir> <output> [--with-sounds]`: the whole chain with no Java
//! installed and no Python: download, temporary Java, prepare, remove Java.

use mc_prepare::{prepare_game, Config};
use std::sync::atomic::AtomicBool;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        eprintln!("usage: prepare-game <root> <data-dir> <output> [--with-sounds]");
        std::process::exit(2);
    }
    let config = Config { root: a[0].clone().into(), data_dir: a[1].clone().into(), output: a[2].clone().into(), with_sounds: a.iter().any(|x| x == "--with-sounds") };
    let last = std::sync::atomic::AtomicU32::new(101);
    let progress = |f: f32| {
        let pct = (f * 100.0) as u32;
        if last.swap(pct, std::sync::atomic::Ordering::Relaxed) != pct && pct % 10 == 0 {
            eprintln!("[{pct}%]");
        }
    };
    match prepare_game(&config, &AtomicBool::new(false), &|m| eprintln!("{m}"), &progress) {
        Ok(dir) => println!("prepared: {}", dir.display()),
        Err(e) => {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
    }
}
