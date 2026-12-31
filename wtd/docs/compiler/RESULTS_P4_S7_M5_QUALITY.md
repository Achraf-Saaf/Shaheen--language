# RESULTS — P4/S7 M5 quality, performance, and robustness gates (part 1)

**Date:** 2026-12-30 · **Slice:** P4/S7 · **Prereg:**
`docs/compiler/AO-P4-S7-M5-QUALITY-PREREG-01.md`
(SHA-256 `088FC6BE97750EF871EA7AECBC0D85150B540EBEBE5B4C6A7A50904E22540B90`,
frozen before production changes)

## 1. What was built

- **`tests/p4_s7_m5_quality_gates.rs`** (new, 6 controls):
  - `m5_determinism_100_runs_identical` — 14-source corpus × `lint::analyze`
    ×100 runs → byte-identical `(code, severity, UTF-16 range, message)`
    every run (G1).
  - `m5_robustness_corpus_in_bounds` — mid-typing unterminated string,
    unclosed comment, CRLF, BOM, emoji+RTL, 10k lines, empty file → no
    panic; every diagnostic range inside line UTF-16 bounds (G2).
  - `m5_analysis_latency_p95` / `m5_completion_latency_p95` /
    `m5_hover_latency_p95` — ≥30 timed runs each on a 500-line file:
    p95 ≤ 150 ms / ≤ 100 ms / ≤ 50 ms (G3/G4/G5). Measured at the
    analysis/symbol layer — the 300 ms debounce and IPC are frontend
    policy, stated honestly per prereg §5.
  - `m5_sidecar_rss_10k_lines_bounded` — real `shahin-lsp` process,
    `initialize` + `didOpen` 10k-line doc, RSS sampled after
    `publishDiagnostics` via `tasklist` (Windows) / `/proc` (Linux),
    assert ≤ 200 MB, single sample — no retry-until-pass (G6).
- **`src/lsp/lint.rs`** — gate-found defect fix: the parser-stage
  fabricated 1-unit underline is now clamped to the line's UTF-16 length.
  An EOF syntax error on a file ending with a newline landed on the
  phantom empty last line where `col0 + 1` was out of bounds (found by
  G2, fixed at the tooling boundary — no compiler semantics touched).
- **`shahin_ide/src-tauri/src/lib.rs`** — `lsp_kill` command delegating
  to `LspManager::kill_sidecar` (14 `lsp_*` commands) so the frontend/E2E
  can exercise mid-session death.
- **`shahin_ide/src-tauri/tests/lsp_transport.rs`** —
  `p4s7_kill_sidecar_degraded_restart_resumes_diagnostics`: real
  `shahin-lsp`, baseline `publishDiagnostics` with `E-UNKNOWN-NAME`,
  `kill_sidecar` → `degraded` → `lsp_start` → `ready` → re-`did_open` →
  **fresh** `publishDiagnostics` for the same URI (G7 server side).
- **`shahin_ide/src/lspSession.ts`** — M5 automatic recovery (G7 client
  side): the session now tracks `openDocs` (`uri → latest text`,
  updated on open/change/close). On a `degraded` status event it
  schedules a **bounded** automatic `lsp_start` (max 2 attempts, 500 ms
  apart, cancelled by `stop()`/`dispose()`); on the next `ready` it
  replays `lsp_did_open` for every tracked document with its **latest**
  text through the existing per-URI `docOps` chain (`didOpen` is
  idempotent server-side — `document_opened` overwrites). Docs edited
  during the outage converge: replay carries post-change text.
- **`shahin_ide/scripts/lsp-session.test.mjs`** — 4 new controls
  (auto-restart+replay, latest-text convergence, no auto-restart after
  clean stop, bounded two-attempt budget).

## 2. Measurements

| Gate | Result |
|---|---|
| `p4_s7_m5_quality_gates` debug | **6/6** (46.7s standalone; 47.1s in full debug chain) |
| `p4_s7_m5_quality_gates` release | **6/6** (8.6s standalone; 17.3s in full release chain) |
| `lsp_transport` (incl. new recovery test) | **16/16** (5.91s) |
| `npm test` | **79/79** (11+13+15+6+20+14) |
| `tsc && vite build` | green |
| Mutation gate `p4-s7-m5-quality` | **4/4 killed, 4/4 restored byte-identical** |
| Full debug chain | _see §5_ |
| Full release chain | _see §5_ |

Latency gates: each control asserts its own p95 budget in-test
(analysis ≤150 ms, completion ≤100 ms, hover ≤50 ms on a 500-line file);
the tests print no p95 value, so the recorded fact is "budget satisfied
in debug and release", not a numeric table. Budgets are gates, not
targets.

RSS sample: printed by `m5_sidecar_rss_10k_lines_bounded` only under
`-- --nocapture` (single sample after `publishDiagnostics` on the 10k-line
doc). Direct run of the release test binary at freeze:
**RSS = 10,113,024 bytes (9 MiB)**, budget 200 MB — recorded as measured,
win or lose. An earlier pre-fix helper run parsed `0 MiB` from Windows'
thousands separator (`"12,345 K"` split on a bare comma); the parser was
fixed to keep the digits and the control now asserts `rss > 0` so a
zero/garbage sample can never pass silently.

## 3. Gate-found defect (fixed in-slice)

`m5_robustness_corpus_in_bounds` failed on the `syntax_error` corpus
case (`متغير س = \n`): the parser-stage diagnostic fabricated range
`(line 1, col 0..1)` on the phantom empty last line (UTF-16 length 0).
Fixed in `src/lsp/lint.rs` by clamping the fabricated underline to the
line's UTF-16 length. This is the first defect the M5 robustness gate
caught that no earlier slice's controls covered.

### 3b. Prereg deviation (declared explicitly)

The frozen prereg §1 listed only `lib.rs`, `lspSession.ts`, tests and docs
as production changes and said "No changes to `src/` compiler code".
`src/lsp/lint.rs` was nevertheless modified **after** freeze when the G2
gate itself failed, because the defect is in the LSP tooling's diagnostic
range fabrication (not compiler semantics) and leaving it would have meant
relaxing/ignoring G2. Decision: keep the fix, disclose it here; no gate,
threshold, or corpus case was relaxed. All other production changes stay
inside the frozen list. Prereg control names were descriptive drafts; the
landed test names are the ones cited in §1 (`p4s7_kill_sidecar_degraded_
restart_resumes_diagnostics`; `session_auto_restarts_on_degraded_and_
replays_docs`; `session_recovery_uses_latest_text_and_converges`;
`session_no_auto_restart_when_stopped_cleanly`;
`session_recovery_bounded_two_attempts_then_stays_degraded`), and the G1
corpus holds 14 sources rather than the draft's 8.

## 4. Concurrency incident (honest record)

A parallel agent (Freebuff/Codebuff) ran `git stash`-class and
mutation-gate operations on the same tree during this slice:

- Their gate run of `p4s7-kill-sidecar-noop` (pid observed running
  `source_mutation_gate.py --only p4s7-kill-sidecar-noop`) raced my
  full-gate run: my run recorded SURVIVED for that mutant while the
  file was mid-mutation by their process; two cargo mutants were left
  applied on disk after interrupted runs (detected via `git diff`
  showing `// mutation:` comments, restored via `git checkout`).
- Resolution: waited for their run to finish (their report
  `p4_s7_report4.json` independently records the same mutant **KILLED**),
  restored both files, re-verified all anchors, and re-ran the full
  gate cleanly → **4/4 killed, 4/4 restored** in
  `target/mutation_gate/p4_s7_report.json`.
- Mutant `p4s7-document-opened-skips-analyze` also needed two retargets
  (src-tauri transport test → `--bin` → `--lib`): runners that never
  rebuild the `shahin` lib crate cannot kill a lib mutation — both
  SURVIVEDs were honest runner-scope artifacts, documented in the
  manifest `note` fields.

## 5. Full chains

- Debug: **336 result lines, 5180 passed / 0 failed / 51 ignored,
  EXIT=0** (`.temp/chain_s7_debug.log`; includes the 6 new S7 controls).
  First attempt died on `shahin-lsp.exe` file lock — the live-E2E
  `tauri dev` sidecar was still running; killed the dev app and re-ran
  clean (environmental artifact, not a test failure).
  Neighbors inside the same chain: `dx2` 12, `dx3_closure` 18,
  `dx3_completion` 13, `dx4` 12, `dx7` 16, `p4_s1` 19, `p4_s6` 4,
  `p4_s7_m5_quality_gates` 6 (47.1s).
- Release: **337 result lines, 5183 passed / 0 failed / 51 ignored,
  EXIT=0** (`.temp/chain_s7_release.log`; S7 in-chain 6/6 in 17.3s;
  neighbors `dx2` 12, `dx3_closure` 18, `dx3_completion` 13, `dx4` 12,
  `dx7` 16, `p4_s1` 19, `p4_s6` 4). The one-extra target relative to
  debug is `tests/ownership_adversarial_fuzz_p0_2.rs`, added by a
  parallel ownership-fuzz commit (`7357044a`, 03:44) while the release
  chain was running; no S7 source file changed during either chain.
- Freeze snapshot: `%TEMP%\shahin_snap_live26_20261230` +
  `snap_live26_hashes_20261230.txt` — **601/601 `.rs`** (live25's 633
  included 16 stale `.build-temp` mocks + 18 `src-tauri/target`
  build-script outputs; true source count 599 + 2 new test files:
  `p4_s7_m5_quality_gates.rs` and the other agent's committed
  `evidence_drift_accepted.rs`). live26 was taken before the full chains
  finished; a post-chain re-freeze (`live27`, then `live28` after the
  parallel agent's live edit to `ownership_adversarial_fuzz_p0_2.rs`
  settles) is recorded in §5b below.

### 5b. Post-chain freeze addendum

- `live27` (`shahin_snap_live27_20261230`, 619 `.rs`): verify returned
  `diff_count=1` — `live_mismatch` on the parallel agent's
  `tests/ownership_adversarial_fuzz_p0_2.rs`, which changed at 03:54
  while verify was running (not an S7 file).
- `live28`: `%TEMP%\shahin_snap_live28_20261230` +
  `%TEMP%\snap_live28_hashes_20261230.txt` — **619/619 `.rs`**,
  `expected=619 snapshot=619 live=619`, `diff_count=0` (VERIFY_OK, 03:56).
  This is the freeze of record: taken after both full chains finished and
  after the parallel agent's edit to `ownership_adversarial_fuzz_p0_2.rs`
  had settled for >60s; it records working-tree truth at that instant
  (including that other agent's still-uncommitted test file), not commit
  truth. Any later edit to any `.rs` invalidates a fresh verify by design.

## 5c. File hashes at freeze (SHA-256)

| Path | SHA-256 |
|---|---|
| `docs/compiler/AO-P4-S7-M5-QUALITY-PREREG-01.md` | `088FC6BE97750EF871EA7AECBC0D85150B540EBEBE5B4C6A7A50904E22540B90` |
| `tests/p4_s7_m5_quality_gates.rs` | `95DC456804B9DBA0BA8F6FD3D536D7E73D1B96113368E97A143261B59EAEEB14` |
| `shahin_ide/src/lspSession.ts` | `B3DF66E531D4547707D936933E140059964280543CAFDC8A1AE7C06AA5B3FF52` |
| `shahin_ide/src-tauri/src/lib.rs` | `8169492551405D20E0FB0C3CFF8E56DB7DED3C96240F380E73142C5E86C0A5B0` |
| `shahin_ide/src-tauri/tests/lsp_transport.rs` | `ECFCAB5A90DBC50E89E05AF1FB71B4533F9B2A8916C5B401AB024B1C7AC165A1` |
| `shahin_ide/scripts/lsp-session.test.mjs` | `6251B6ECC6378EAA0ADBAEED07E02B336E403C34DB131AA673CC609650D1C039` |
| `src/lsp/lint.rs` | `8AA5789497700415D2F43B2C8AFE62876D8B0AB7F836A5C5E0B6442FBB45291E` |
| `tools/mutations/p4-s7-m5-quality-2026-12-30.json` | `83D34250F9414D0FE3CF0BF0E92D8681C77E948DD3391AA21A948EE110E38BE2` |

## 6. Live E2E (manual checklist, Tauri shell)

`npm run tauri:dev` on this tree; workspace `D:\wtd\wtd`;
`tmp/e2e_m3_type.sha` opened.

| Step | Observed |
|---|---|
| Baseline | status bar `LSP: جاهز`, latency shown |
| `Stop-Process` on `shahin-lsp.exe` (pid 22244) | new `shahin-lsp.exe` (pid 20396) spawned **without user action**; status returned `جاهز` (latency 97 ms) |
| Second kill (pid 20396, file open) | new sidecar (pid 14264) auto-spawned; `LSP: جاهز` again |

Two consecutive kill→auto-restart→ready cycles observed live. The
document-replay half is proven by `lsp-session.test.mjs` (replayed
`didOpen` carries latest text) and `lsp_transport.rs` (fresh
`publishDiagnostics` after restart); gutter-level visual confirmation
of restored squiggles was not separately screenshotted — recorded
honestly rather than claimed.

## 7. Status

- **M5 part 1 gates: closed by measurement** (G1–G7 + G8 re-verified).
- **P4 is not closed**: M6 packaging (sidecar bundling + version
  handshake), remaining M5 items if any are declared, and P5
  re-certification of HEAD.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains.
