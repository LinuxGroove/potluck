//! Potluck on Android: the game's own main.rs, built as the library that
//! mobile/android's activity loads. What touch adds is in the game itself
//! (`potluck::touch`).

#![cfg(target_os = "android")]

use bevy::android::{ANDROID_APP, android_activity::AndroidApp};

#[path = "../../potluck/src/main.rs"]
#[allow(dead_code)]
mod game;

/// Called by GameActivity on a thread of its own once the app is up.
// SAFETY: the one function of this name in the app
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    // the app's folder a computer can see over USB, so logs and worlds can be
    // copied off (Android/data/<the app>/files)
    let home = app.external_data_path().or_else(|| app.internal_data_path());
    // SAFETY: before the game starts any thread that reads the environment
    unsafe {
        if let Some(dir) = app.internal_data_path() {
            let tmp = dir.join("tmp");
            let _ = std::fs::create_dir_all(&tmp);
            std::env::set_var("TMPDIR", tmp);
        }
        if let Some(home) = &home {
            let _ = std::fs::create_dir_all(home);
            std::env::set_var("POTLUCK_HOME", home);
            // there's no command line: `args.txt` there stands in for it,
            // with NAME=value words for the environment
            let said = std::fs::read_to_string(home.join("args.txt")).unwrap_or_default();
            let (args, vars): (Vec<&str>, Vec<&str>) = said.split_whitespace().partition(|w| w.starts_with("--"));
            for (name, value) in vars.iter().filter_map(|v| v.split_once('=')) {
                if !name.is_empty() {
                    std::env::set_var(name, value);
                }
            }
            std::env::set_var("POTLUCK_ARGS", args.join(" "));
        }
    }
    let _ = ANDROID_APP.set(app);
    game::main();
    // Android would keep this process for the next start, which needs a fresh one
    std::process::exit(0);
}
