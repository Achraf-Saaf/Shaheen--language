# RESULTS — P4/S8 M6 packaging and documentation

**Date:** 2026-12-30 · **Slice:** P4/S8 · **Prereg:**
`docs/compiler/AO-P4-S8-M6-PACKAGING-PREREG-01.md`
(SHA-256 `7A2FF7EDA1AC0D168C98F35D922A67F37B6E0F5F3C948C294955444B07BA565E`,
frozen before production changes)

## 1. What was built

- **`src/bin/shahin_lsp.rs`** — `--version` prints `shahin-lsp <CARGO_PKG_VERSION>`
  and exits before the stdio loop (6 lines, early-exit only).
- **`src/main.rs`** — `--version` prints `shahin <CARGO_PKG_VERSION>` and exits
  early (committed upstream by the parallel ownership agent inside `d974b5c9`;
  verified live: `shahin 0.1.0`, exit 0).
- **`src/lsp_server.rs`** — `server_info.version` now
  `env!("CARGO_PKG_VERSION")` (was hardcoded `"0.1.0"`) — single source of truth.
- **`shahin_ide/src-tauri/src/lsp_client.rs`** — `verify_version_pair`:
  after `initialize`, compares the sidecar's `serverInfo.version` against
  `<sidecar_dir>/shahin.exe --version` (semver token extracted from stdout).
  Mismatch, missing sibling, unparseable output, or non-zero exit → kill the
  sidecar tree, status `degraded`, `Err` — fail-closed on every unverifiable
  step. Applies to explicit `SHAHIN_LSP_BIN` overrides too.
- **`shahin_ide/src-tauri/src/lib.rs`** — `lsp_start` resolves bundled
  candidates (`<current_exe_dir>/shahin-lsp.exe`, then Tauri resource dir)
  and forwards the first existing one to `LspManager::start`.
- **`shahin_ide/src-tauri/tauri.conf.json`** — `bundle.externalBin:
  ["binaries/shahin-lsp"]` (Tauri v2 sidecar naming).
- **`shahin_ide/scripts/bundle-sidecar.ps1`** (new) + `npm run bundle:sidecar`
  — copies `target/<profile>/shahin-lsp.exe` to
  `src-tauri/binaries/shahin-lsp-x86_64-pc-windows-msvc.exe`; refuses when the
  source binary is missing.
- **`shahin_ide/scripts/tauri.ps1`** — stages the sidecar automatically:
  debug profile for `dev`, release for `build` (a packaged installer can
  never silently ship a debug sidecar).
- **`shahin_ide/.gitignore`** — `src-tauri/binaries/` excluded (binary
  artifact, never committed).
- **`shahin_ide/src-tauri/tests/lsp_transport.rs`** — 6 new S8 controls +
  mock-harness upgrades (`serverInfo.version` in the mock, staged fake
  `shahin.exe` sibling, `mock_sidecar_versioned` helper, build mutex).
- **`tests/p4_s8_m6_packaging_controls.rs`** (new, root crate) — 2 controls
  via `CARGO_BIN_EXE_*` so the mutation gate rebuilds mutated bins in one
  cargo invocation.
- **`shahin_ide/scripts/bundle-config.test.mjs`** (new) — 5 static pins:
  externalBin entry, bundle:sidecar script, triple-suffixed target path,
  lsp_client handshake/bundled wiring, `bundled.as_deref()` forwarding in
  lib.rs, gitignore coverage.
- **Docs** — `shahin_ide/README.md` new «محلل الشاهين (LSP) والتغليف»
  section (resolution order, handshake semantics, recovery, packaging,
  test commands); stale «not wired» bullet replaced with the honest current
  state; `AO-E2E-SWEEP-01.md` §8 debt-status addendum (DEBT-E2E-05/06 still
  open on the run path; LSP channel carries real ranges meanwhile).

## 2. Measurements

| Gate | Result |
|---|---|
| `lsp_transport` (22 tests, incl. 6 new S8) | **22/22** (6.48s) |
| `p4_s8_m6_packaging_controls` debug | **2/2** (1.03s) |
| `p4_s8_m6_packaging_controls` release | **2/2** |
| `bundle-config.test.mjs` | **5/5** |
| `npm test` (full chain) | **84/84** (11+13+15+6+20+14+5) |
| `tsc --noEmit && vite build` | green |
| Neighbor root targets (`p4_s1`, `p4_s6`, `p4_s7`, `p4_s8`) | see §4 |
| Mutation gate `p4-s8-m6-packaging` | **3/3 killed, 3/3 restored byte-identical** |
| `shahin --version` / `shahin-lsp --version` (debug+release) | `shahin 0.1.0` / `shahin-lsp 0.1.0`, exit 0 |
| `bundle-sidecar.ps1 -Profile release` | staged 4,983,808-byte sidecar |

### Mutation detail

| Mutant | Killer | Runner |
|---|---|---|
| `p4s8-handshake-accepts-any-version` (`if false && …`) | `p4s8_handshake_mismatch_is_refused_fail_closed` | cargo → src-tauri `lsp_transport` |
| `p4s8-bundled-candidate-dropped` (`bundled.as_deref()` → `None`) | static pin `lsp_client.rs keeps bundled resolution…` | node → `bundle-config.test.mjs` |
| `p4s8-lsp-version-flag-removed` | `p4s8_lsp_version_flag_exits_without_stdio` | cargo → root `p4_s8_m6_packaging_controls` (rebuilds bin via `CARGO_BIN_EXE`) |

## 3. Test-harness defects found and fixed during the slice

- `mock_sidecar()` raced: two tests compiling `rustc -o mock_lsp.exe` into
  the same per-pid dir concurrently → one `rustc` failed on the locked
  output. Fixed with `MOCK_BUILD_LOCK` mutex.
- `mock_sidecar_versioned("nocompiler", "1.2.3", …)` hit
  `assert_ne!(text, MOCK_RS)` because substituting the default version is a
  no-op — replaced with a `contains` assertion that is meaningful for
  non-default versions.
- The pre-existing `p4s3_malformed_frames` test would have broken under the
  new handshake (mock had no `serverInfo`, no `shahin.exe` sibling) — the
  mock now reports `serverInfo.version="1.2.3"` and a staged fake
  `shahin.exe` prints `shahin 1.2.3`, so the framing control still reaches
  `ready` through the real handshake path.
- Bundled-path assertion initially compared against
  `canonicalize()` (verbatim `\\?\` prefix); `resolve_sidecar` returns the
  path as passed — assertion corrected to equality.

## 4. Gates status

- Neighbor root targets `p4_s1_lsp_contract_controls` **19/19**,
  `p4_s6_prepare_rename_controls` **4/4**,
  `p4_s7_m5_quality_gates` **6/6** (46.2s), `p4_s8_m6_packaging_controls`
  **2/2** — all green in one debug invocation (EXIT=0).
- `p4_s8_m6_packaging_controls --release`: **2/2** (0.16s).
- Full debug/release chains: **not required by prereg §4** (gate list is
  explicit); `src/lsp_server.rs` change is a one-line version literal.
  Recorded honestly — a full chain remains advisable before P5
  re-certification of HEAD.
- `tauri build` installer: **not run** (prereg §4 declared limit) —
  bundling is validated by config/script/resolution controls only.

## 5. Declared limits (prereg §5)

- The handshake compares version **strings**, not binary provenance —
  supply-chain verification is out of scope.
- Packaged layout: the handshake probes `shahin.exe` **next to the
  sidecar**. `bundle.externalBin` ships only `shahin-lsp`; a packaged
  install without a sibling `shahin.exe` refuses LSP start (fail-closed,
  documented in README). Bundling `shahin.exe` itself and teaching
  `compiler_binary()` the bundled layout is follow-up work.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains; P5
  re-certification of HEAD is still required.
