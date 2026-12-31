//! P4/S8 — M6 packaging controls (root-crate side).
//!
//! Frozen contract: docs/compiler/AO-P4-S8-M6-PACKAGING-PREREG-01.md §2.
//! The process-level twins of these assertions live in
//! `shahin_ide/src-tauri/tests/lsp_transport.rs`; these root-side copies
//! exist so `cargo test` rebuilds the mutated binaries through
//! `CARGO_BIN_EXE_*` — the mutation gate needs a single cargo command that
//! both rebuilds `shahin-lsp`/`shahin` and exercises `--version`.

use std::process::Command;

fn semver_token(text: &str) -> bool {
    text.split_whitespace().any(|t| {
        let parts: Vec<&str> = t.split('.').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    })
}

#[test]
fn p4s8_shahin_version_flag_prints_semver() {
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--version")
        .output()
        .expect("shahin --version must run");
    assert!(out.status.success(), "exit: {:?}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(semver_token(&text), "no semver in: {text:?}");
}

#[test]
fn p4s8_lsp_version_flag_exits_without_stdio() {
    let out = Command::new(env!("CARGO_BIN_EXE_shahin-lsp"))
        .arg("--version")
        .output()
        .expect("shahin-lsp --version must run");
    assert!(
        out.status.success(),
        "--version must exit promptly, not enter the stdio loop: {:?}",
        out.status
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        semver_token(&text),
        "no semver in shahin-lsp --version output: {text:?}"
    );
}
