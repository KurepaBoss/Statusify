// Standalone path tests: rustc --edition=2021 --test tests/linux_paths.rs -o /tmp/statusify-path-tests
// Run with --test-threads=1 because the XDG check changes this test process's environment.
#![allow(dead_code)]
#[path = "../src-tauri/src/datadir.rs"]
mod datadir;
#[path = "../src-tauri/src/platform.rs"]
mod platform;
mod state {
    pub fn now_ms() -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_data_and_config_follow_xdg() {
    let root = std::env::temp_dir().join(format!("statusify-xdg-check-{}", std::process::id()));
    std::env::set_var("HOME", &root);
    std::env::set_var("XDG_DATA_HOME", root.join("data"));
    std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    std::env::remove_var("STATUSIFY_DATA_DIR");
    let resolved = datadir::choose();
    assert_eq!(resolved.dir, root.join("data/statusify"));
    assert_eq!(resolved.mode, datadir::Mode::AppData);
    assert_eq!(platform::spicetify_root(), Some(root.join("config")));
    std::env::set_var("XDG_CONFIG_HOME", "relative-is-invalid");
    assert_eq!(platform::spicetify_root(), Some(root.join(".config")));
    std::env::set_var("STATUSIFY_DATA_DIR", root.join("override"));
    assert_eq!(datadir::choose().dir, root.join("override"));
}
