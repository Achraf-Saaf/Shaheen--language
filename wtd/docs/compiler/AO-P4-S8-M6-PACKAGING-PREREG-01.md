# AO-P4-S8-M6-PACKAGING — Preregistration (frozen before production changes)

**Status:** FROZEN — 2026-12-30
**Slice:** P4/S8 — M6 packaging and documentation
**Plan authority:** `docs/compiler/AO-IDE-PROGRAM-01-STATE-AND-PLAN.md` §M6
**Depends on:** P4/S1–S7 (all closed by measurement)

## 0. Scope

M6 requires: bundle `shahin-lsp.exe` as a Tauri sidecar (`externalBin`),
a version handshake against `shahin --version` refusing a mismatched
pair, README/architecture docs, and the E2E-sweep doc update. This
slice implements all of it.

## 1. Production changes allowed (frozen list)

1. `src/bin/shahin_lsp.rs` — accept `--version`: print
   `shahin-lsp <CARGO_PKG_VERSION>` and exit 0 **before** entering the
   stdio server loop. No other args are interpreted (unknown args keep
   current behavior: ignored, server runs — unchanged).
2. `src/main.rs` — accept `--version`: print the crate version and
   exit 0 early, before `validate_cli_args`/compile paths. Added to the
   arg surface minimally; no other flag behavior changes.
3. `src/lsp_server.rs` — `server_info.version` uses
   `env!("CARGO_PKG_VERSION")` instead of the hardcoded `"0.1.0"`
   (same value today; removes a second source of truth).
4. `shahin_ide/src-tauri/src/lsp_client.rs` — `LspManager::start`
   performs the version handshake: probe `<sidecar_dir>/shahin.exe
   --version` (the compiler binary sibling of the resolved sidecar),
   compare its version against the `serverInfo.version` returned by
   the sidecar's `initialize` response. Mismatch or unparseable probe
   → kill the sidecar tree, status `degraded`, `Err` returned
   (fail-closed). Matching → proceed as today.
   - `SHAHIN_LSP_BIN` explicit override: handshake still applies
     (a mismatched explicit pair is refused the same way).
   - Missing `shahin.exe` sibling → handshake cannot verify → refuse
     with a clear error (fail-closed; documented).
5. `shahin_ide/src-tauri/src/lib.rs` — `lsp_start` passes a `bundled`
   candidate to `LspManager::start`: `<current_exe_dir>/shahin-lsp.exe`
   then `<resource_dir>/shahin-lsp.exe` (first existing wins; `None`
   when neither exists — dev path unchanged).
6. `shahin_ide/src-tauri/tauri.conf.json` — `bundle.externalBin`
   entry for the sidecar.
7. `shahin_ide/package.json` + `scripts/bundle-sidecar.ps1` (new) —
   `bundle:sidecar` copies `target/release/shahin-lsp.exe` to
   `src-tauri/binaries/shahin-lsp-<target-triple>.exe` (Tauri v2
   sidecar naming); refuses to run if the release binary is missing.
8. Docs: `shahin_ide/README.md` (architecture, env vars, failure
   modes, exact test commands — remove stale "not wired" text),
   `docs/compiler/AO-E2E-SWEEP-01.md` closed-debt update, RESULTS/
   MILESTONE/STATUS/PLAN/TODO, mutation manifest.

No changes to diagnostic semantics, LSP methods, or CAUTION status.

## 2. Controls (all must pass debug + release where applicable)

### Rust — `shahin_ide/src-tauri/tests/lsp_transport.rs` (new tests)

- `p4s8_shahin_version_flag_prints_semver`: run
  `target/debug/shahin.exe --version` → exit 0, stdout parses as a
  semver-ish `X.Y.Z`.
- `p4s8_lsp_version_flag_exits_without_stdio`: run
  `target/debug/shahin-lsp.exe --version` → exit 0 quickly, stdout
  contains the crate version, no LSP framing on stdout.
- `p4s8_handshake_match_allows_start`: real sidecar + real `shahin.exe`
  sibling → `manager.start` reaches `ready` (already covered by
  `started_manager`; asserted explicitly here).
- `p4s8_handshake_mismatch_refused`: mock sidecar (rustc-compiled,
  existing harness pattern) whose `initialize` result carries
  `serverInfo.version = "0.0.0-mismatch"` → `manager.start` returns
  `Err`/`degraded`, sidecar tree killed, no `ready` event.
- `p4s8_handshake_missing_shahin_refused`: sidecar whose sibling
  `shahin.exe` is absent (temp dir with only the sidecar) → start
  refused fail-closed.
- `p4s8_bundled_resolution_order`: `resolve_sidecar` returns
  `SidecarSource::Bundled` when target paths are absent and a bundled
  file exists (may already be covered — assert explicitly).

### Static/config — `shahin_ide/scripts/bundle-config.test.mjs` (new, node)

- `tauri.conf.json` `bundle.externalBin` names the sidecar entry.
- `package.json` has `bundle:sidecar`; `scripts/bundle-sidecar.ps1`
  exists and names the triple-suffixed target path.
- `lsp_client.rs` source contains the bundled-candidate wiring
  (static pin, same style as existing `p4s3` static checks).

## 3. Mutation manifest

`tools/mutations/p4-s8-m6-packaging-2026-12-30.json`, ≥3 mutants:

1. `lsp_client.rs`: handshake comparison accepts any version
   (e.g., compare removed) → mismatch control fails.
2. `lsp_client.rs`: bundled candidate never passed (`None`) →
   bundled-resolution/static control fails.
3. `shahin_lsp.rs`: `--version` flag removed → version-flag control
   fails (server would block on stdio instead of exiting).

## 4. Gates

- New controls green debug + release; neighbors `lsp_transport` full
  suite, `p4_s7`, `p4_s1`, `p4_s6`, `npm test`, `tsc && vite build`.
- Mutation gate all killed + restored byte-identical.
- `cargo build --bin shahin-lsp` still produces a working stdio server
  (the `--version` early-exit must not affect normal startup).
- `tauri build` itself is NOT run in this slice (heavy, needs signing
  decisions) — bundling is config + script + resolution; the actual
  installer build is recorded as a declared limit.
- Docs checks: README no longer claims the IDE is "not wired".

## 5. Honesty clauses

- The handshake compares the **compiler binary's** `--version` output
  against the sidecar's LSP `serverInfo.version`; it does not
  cryptographically verify binaries (that is M6-adjacent supply-chain
  work, out of scope — recorded as a limit).
- `tauri build` bundling is validated by config/script/resolution
  controls only; no installer artifact is produced or claimed.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains; P4
  closes only after this slice's gates pass, and P5 re-certification
  of HEAD is still required.
