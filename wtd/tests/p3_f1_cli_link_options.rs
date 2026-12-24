use std::process::Command;

fn shahin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shahin"))
}

#[test]
fn link_lib_requires_value() {
    let out = shahin().arg("--link-lib").output().expect("run");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn link_lib_rejects_dash_value() {
    let out = shahin().args(["--link-lib", "-foo"]).output().expect("run");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn link_dir_requires_value() {
    let out = shahin().arg("--link-dir").output().expect("run");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn link_dir_rejects_dash_value() {
    let out = shahin().args(["--link-dir", "-x"]).output().expect("run");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn pkg_build_rejects_unknown_tail_option() {
    let dir = tempfile::tempdir().expect("dir");
    // create minimal package
    std::fs::write(dir.path().join("shahin.toml"), "[package]\nname = \"t\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.sha"), "دالة رئيسية() -> عدد { رجع 0 }\n").unwrap();
    let out = shahin()
        .args(["--pkg", "build", "--bogus"])
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn pkg_build_accepts_link_options_in_tail() {
    let dir = tempfile::tempdir().expect("dir");
    std::fs::write(dir.path().join("shahin.toml"), "[package]\nname = \"t\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.sha"), "دالة رئيسية() -> عدد { رجع 0 }\n").unwrap();
    let out = shahin()
        .args(["--pkg", "build", "--link-lib", "m", "--link-dir", "."])
        .current_dir(dir.path())
        .output()
        .expect("run");
    // Should not fail due to option validation; build itself may succeed.
    assert_ne!(out.status.code(), Some(2));
}
