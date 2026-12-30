// P4/S8 controls — M6 packaging static pins.
// Prereg: docs/compiler/AO-P4-S8-M6-PACKAGING-PREREG-01.md §2.
// These are source/config pins (same style as the p4s3 static checks):
// they fail if the bundling wiring is removed or silently weakened.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const root = new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
const read = (rel) => readFileSync(new URL(rel, `file://${root}/`), "utf8");

test("tauri.conf.json declares the shahin-lsp externalBin sidecar", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  const bins = conf?.bundle?.externalBin ?? [];
  assert.ok(
    bins.includes("binaries/shahin-lsp"),
    `bundle.externalBin must name binaries/shahin-lsp, got ${JSON.stringify(bins)}`,
  );
});

test("package.json exposes bundle:sidecar and tauri.ps1 stages it", () => {
  const pkg = JSON.parse(read("package.json"));
  assert.ok(pkg.scripts["bundle:sidecar"], "bundle:sidecar script missing");
  const tauriPs1 = read("scripts/tauri.ps1");
  assert.ok(
    tauriPs1.includes("bundle-sidecar.ps1"),
    "tauri.ps1 must stage the sidecar before dev/build",
  );
  assert.ok(
    tauriPs1.includes('"release"') && tauriPs1.includes('"debug"'),
    "tauri.ps1 must pick the profile matching the mode",
  );
});

test("bundle-sidecar.ps1 targets the triple-suffixed binaries path", () => {
  const ps1 = read("scripts/bundle-sidecar.ps1");
  assert.ok(ps1.includes("binaries"), "must write under src-tauri/binaries");
  assert.ok(
    ps1.includes("shahin-lsp-") && ps1.includes("$Triple"),
    "must produce shahin-lsp-<target-triple>.exe per Tauri v2 externalBin",
  );
  assert.ok(
    ps1.includes("target") && ps1.includes("release"),
    "must copy from target/<profile>/shahin-lsp.exe",
  );
});

test("lsp_client.rs keeps bundled resolution and the version handshake", () => {
  const src = read("src-tauri/src/lsp_client.rs");
  assert.ok(src.includes("SidecarSource::Bundled"), "bundled source variant missing");
  assert.ok(src.includes("verify_version_pair"), "version handshake missing");
  assert.ok(
    src.includes("serverInfo"),
    "handshake must read serverInfo.version from initialize",
  );
  assert.ok(
    src.includes("--version"),
    "handshake must probe the compiler's --version",
  );

  // lib.rs must actually PASS the bundled candidate into start() — a
  // resolver that supports Bundled is dead code if the command drops it.
  const lib = read("src-tauri/src/lib.rs");
  assert.ok(
    lib.includes("bundled.as_deref()"),
    "lsp_start must forward the bundled sidecar candidate to LspManager::start",
  );
});

test("binaries output is gitignored (artifact, never committed)", () => {
  const gi = read(".gitignore");
  assert.ok(
    gi.includes("src-tauri/binaries/"),
    ".gitignore must exclude the staged sidecar binary",
  );
});
