# RESULTS — P4/S6 LSP surface expansion 1: prepareRename end-to-end

**Date:** 2026-12-29 · **Slice:** P4/S6 · **Prereg:**
`docs/compiler/AO-P4-S6-LSP-SURFACE-1-PREREG-01.md`
(SHA-256 `77AC65DB046E036986AECB2622885E8BE00D7AB7D59DDCB6B918031CA420ADA5`,
frozen before production changes)

## 1. What was built

Closes the prepareRename gap declared in the S5 prereg §4. The
backend (`symbols::prepare_rename`, `handle_prepare_rename`,
dispatcher arm, `dx7`/`p4_s1` probes) already existed; this slice
makes it reachable and honest end-to-end.

- **`src/lsp_server.rs`** — `rename_provider` now advertises
  `OneOf::Right(RenameOptions { prepare_provider: Some(true) })` →
  `"renameProvider": { "prepareProvider": true }`. No other
  capability touched; unadvertised methods still `-32601`.
- **`shahin_ide/src-tauri/src/lsp_client.rs`** —
  `LspManager::prepare_rename(uri, position)` →
  `textDocument/prepareRename` via `doc_request` (same containment,
  version tagging, timeout rules as every document command).
- **`shahin_ide/src-tauri/src/lib.rs`** — `lsp_prepare_rename`
  command registered (13 `lsp_*` commands total).
- **`shahin_ide/src/shahinLsp.ts`** — `lspRenameSymbol` now calls
  `lsp_prepare_rename` BEFORE prompting: `null`/missing range →
  `notify` + abort (no prompt, no `lsp_rename` request); request
  error → `notify` + abort (fail-closed); success → the returned
  UTF-16 range is selected in the editor and its text prefills
  `promptRename`. `LspBinding` surface unchanged (decision frozen
  in prereg §1.3).
- **`tests/p4_s1_lsp_contract_controls.rs`** — the
  `renameProvider === true` pin updated to the new options-object
  shape (`prepareProvider === true`); recorded pin update, not a
  weakened assertion.

## 2. Measurements

| Gate | Result |
|---|---|
| `tests/p4_s6_prepare_rename_controls.rs` | **4/4** debug (0.37s) + release (0.22s) |
| `tests/p4_s1_lsp_contract_controls.rs` | 19/19 (pin updated) |
| `tests/dx7_rename_probes.rs` | 16/16 |
| `shahin_ide` `lsp_transport` | **15/15** (new `p4s6_prepare_rename_routes_and_returns_payload`) |
| `scripts/lsp-nav.test.mjs` | **14/14** (3 new prepare controls) |
| `npm test` | **74/74** |
| `npx tsc --noEmit` + `vite build` | green |
| Mutation gate `p4-s6-lsp-surface-1-2026-12-29.json` | **3/3 killed, 3/3 restored byte-identical** |
| Full debug chain | PENDING — see §5 |
| Full release chain | PENDING — see §5 |

Mutation detail (`target/mutation_gate/report.json`):

- `p4s6-prepare-provider-not-advertised` — `prepare_provider:
  Some(false)` → capability control fails. KILLED (82.5s).
- `p4s6-transport-wrong-method` — client sends
  `textDocument/rename` → transport control fails. KILLED (124.1s).
- `p4s6-frontend-skips-prepare` — pre-check block removed → 4 nav
  controls fail (prompt fires on unrenameable symbols, prefill and
  selection regress). KILLED (45.9s).

Process note: the first gate attempt was killed because mutation 1
lacked a `cargo` argv and defaulted to a full `cargo test` chain;
the manifest was corrected to `--test p4_s6_prepare_rename_controls`
before the recorded run.

## 3. Declared limits (prereg §4, unchanged)

- `PrepareRenameResponse` stays `Range` — no fabricated
  `RangeWithPlaceholder`; prefill comes from the selected text.
- prepareRename is advisory; `textDocument/rename` remains the
  authority (S5 path unchanged).
- No new LSP methods (signatureHelp / documentHighlight /
  workspaceSymbols stay unadvertised per ADR rule 2).
- No frontend fallback when prepare errors — fail-closed.
- **P4 and P5-currency remain open; `CAUTION` remains.** P5 Level-6
  cert passed on HEAD per STATUS; this slice adds new commits.

## 4. Concurrency note

Same hazard as S5, resolved differently: while this slice was
uncommitted, a parallel agent ran `git stash` ("preserve
other-agent WIP before cert", stash@{0} `df008103`) which swept the
S6 worktree + untracked files away, then committed the B30 slice as
`4590e11f`. The S6 files were restored **selectively** from the
stash (`git checkout stash@{0} -- <7 tracked>` +
`stash@{0}^3 -- <5 untracked>`); B30 files were NOT restored because
they are already committed in `4590e11f`. Verified: `git diff
8ca59a3c..HEAD` touches none of the seven tracked S6 paths, so the
stash versions are exactly base+S6. Controls re-verified green on the
restored tree (`p4_s6` 4/4, `p4_s1` 19/19) before the chains. The
stash itself is left in place (`stash@{0}`) — dropping it is the
user's call, not this slice's.

## 5. Chains + freeze

- Debug chain: `target/p4_s6_debug_chain.log` — **339 result lines,
  5135 passed / 0 failed / 51 ignored, EXIT=0**. First attempt died
  at `p3_g4_i32_return_cast` (2 tests, `clang: program not found`)
  because `SHAHIN_LLVM_PREFIX` was not exported into the chain env —
  an environment artifact, not a code failure; the recorded chain
  re-ran with `SHAHIN_LLVM_PREFIX=D:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc`
  and is fully green.
- Release chain: `target/p4_s6_release_chain.log` — **339 result
  lines, 5168 passed / 0 failed / 51 ignored, EXIT=0** (fully green,
  no flakes; `SHAHIN_LLVM_PREFIX` exported as above).
- Freeze `%TEMP%\shahin_snap_live25_20261229` +
  `%TEMP%\snap_live25_hashes_20261229.txt` — **633/633 `.rs`**
  (live24 was already taken by the parallel agent's cert snapshot;
  this slice uses live25).

## 6. File hashes at freeze

| File | SHA-256 |
|---|---|
| `docs/compiler/AO-P4-S6-LSP-SURFACE-1-PREREG-01.md` | `77AC65DB046E036986AECB2622885E8BE00D7AB7D59DDCB6B918031CA420ADA5` |
| `src/lsp_server.rs` | `553F143FD59051EBA14FB55437172D0819D25E50D689A4B8244660625F1A9264` |
| `shahin_ide/src-tauri/src/lsp_client.rs` | `E0568E36268907356B007E30718D25FC7F217F06840A3D0282AE19E6AB3D5C23` |
| `shahin_ide/src-tauri/src/lib.rs` | `76E163C8C7181CC4BCB7DE504816FAED4A35A8BDC937C70877AEEBD4C18C4C51` |
| `shahin_ide/src-tauri/tests/lsp_transport.rs` | `7408EAA7CB1C9D80A3233826D572C137F48E7088CC80A6761A6EA94F344EE3D7` |
| `shahin_ide/src/shahinLsp.ts` | `7E603C52F2C9B36C8DDA2C6B8B826FCBE8C43B7E316C9779EADC95F619739A52` |
| `shahin_ide/scripts/lsp-nav.test.mjs` | `6FC3A43C23A7F16C8778CFBB44C0C25CAC943229D7CD0A06B40D35F85BA69D70` |
| `tests/p4_s6_prepare_rename_controls.rs` | `28B910D48737674A8312CC2DDE774C19FDD9F6B576F9C06925574DE1DB72886E` |
| `tests/p4_s1_lsp_contract_controls.rs` | `2E414666F43A98D2FDF81BB1A3C9BE9770B1B9EC139BF7E0821275A71229F0B0` |
| `tools/mutations/p4-s6-lsp-surface-1-2026-12-29.json` | `780E6A81CBF04A7CBDBFBD464602B7FD01257EC41617B82D580E09AC363D20B6` |

## 7. Status

- **P4 is not closed** — remaining: M3 manual E2E in the Tauri shell,
  further LSP surface work (only if a real implementation + gate
  exists), M5 quality gates, M6 packaging.
- **P5 Level-6 cert passed on HEAD** (STATUS, `a19db68c`); commits
  after that are unattested until the next cert run.
- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains.**
