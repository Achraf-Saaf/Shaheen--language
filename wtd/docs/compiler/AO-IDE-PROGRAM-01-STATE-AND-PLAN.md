# AO-IDE-PROGRAM-01 — State, Architecture Decision, and Rigorous Plan

Status: **living plan** (not a completion claim).
Scope: the Shahin language IDE (`shahin_ide`), the compiler tooling surface
(`src/lsp`, `src/lsp_server.rs`), and the missing CLI contract (`--check --json`).
Evidence date: **2026-11-03**. Branch `milestone/i9.3`, `HEAD = df1efa2`.
No `git add/commit/reset/clean/stash` was performed while producing this plan.

---

## 0. How to read this document

Three kinds of statements appear below and must not be confused:

* **Measured** — produced by a command run in this review; the command is shown.
* **Read** — established by reading the current source; the file and line are shown.
* **Planned** — a proposal. It is not true until its acceptance test runs green.

Anything not marked *Measured* is not evidence of correctness.

---

## 1. Measured baseline

### 1.1 Git

| Item | Value |
| --- | --- |
| Branch | `milestone/i9.3` |
| `HEAD` | `df1efa2` |
| `git status --short` total | **847** entries |
| Modified | 371 |
| Untracked | 469 |
| Deleted | 7 (helper scripts + one cache file; **not restored**) |
| IDE entries under `wtd/shahin_ide` | 29 (16 modified, 13 untracked) |
| LSP entries under `wtd/src/lsp` + `wtd/src/lsp_server.rs` | 8, all modified |
| Recent commits touching IDE/LSP | `9f5fd3b`, `6dfc445`, `e4be3a5`, `4226982` |

The count is **larger than the 636 recorded in the previous snapshot**. The
growth is concentrated in untracked `docs/compiler` and `tests` files; this
session created only this plan document, and the IDE/LSP entry lists are
unchanged. The live count is authoritative; the earlier number is stale.

`shahin_ide` is effectively **uncommitted work**: `App.tsx`, `README.md`,
`src-tauri/src/lib.rs`, `package.json`, and the CodeMirror files are modified,
while `ShahinCodeMirrorEditor.tsx`, `shahinCodeMirror.ts`, the bidi modules, the
generated lexicon, `scripts/`, and `src-tauri/tests/` are untracked.

### 1.2 Build and test matrix (measured 2026-11-03)

| Gate | Command | Result |
| --- | --- | --- |
| LSP diagnostics gates | `cargo test --target x86_64-pc-windows-gnu --test dx2_lsp_gates` | **11 passed / 1 failed** |
| Completion gates | `cargo test --target x86_64-pc-windows-gnu --test dx3_completion_gates` | **13 passed / 0 failed** |
| Hover probes | `cargo test --target x86_64-pc-windows-gnu --test dx4_hover_probes` | **12 passed / 0 failed** |
| IDE frontend logic | `npm test` (in `shahin_ide`) | **45 passed / 0 failed** (11 rtl + 13 ranges + 15 bidi + 6 lexicon) |
| IDE frontend build | `npm run build` | **succeeded** (bundle 593 kB; chunk-size warning only) |
| IDE Rust backend | `npm run test:tauri` | **21 passed / 0 failed / 2 ignored** |
| Compiler lib suite | not re-run in this review | **unknown for the current tree** |

Environment note (measured): the MSVC test link in this host fails on
`_fltused` / stub import libs when `setup_env.ps1` is sourced, and fails on
`memcpy` / `exit` when it is not. The GNU target works and was used above:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
. .\setup_env.ps1
$env:PATH = 'A:\wtd\wtd\w64devkit\bin;' + $env:PATH
$env:TEMP = 'A:\wtd\test-tmp'; $env:TMP = 'A:\wtd\test-tmp'; $env:TMPDIR = 'A:\wtd\test-tmp'
cargo test --target x86_64-pc-windows-gnu --test dx2_lsp_gates
```

This is an environment fact, not a claim that the MSVC build is broken on a
correctly configured machine.

### 1.3 The one measured failure

`tests/dx2_lsp_gates.rs:50` (`type_mismatch_code`) expects exactly one code:

```text
left:  ["E-TYPE", "E-SEMANTIC"]
right: ["E-TYPE"]
```

Input: `متغير س = 5 + "مرحبا"`. Two diagnostics survive for one expression.

Read cause: the surviving pair can come from either channel. The lint channel
dedupes arena diagnostics per `(code, line)` (`src/lsp/lint.rs:136-139`), so two
arena diagnostics with **different codes** on the same line both survive. The
legacy channel is a separate source (`src/lsp/lint.rs:149-173`); its dedupe
only removes a legacy error when the normalized message matches, or when the
stable legacy code equals the arena code on the same line. A code-taxonomy
mismatch defeats both keys. The fix must therefore pin the *pair* and decide
which channel owns the expression, not just rename one code.

This is not cosmetic: duplicate squiggles are the first thing a user sees, and a
wrong second code teaches them to distrust the panel.

---

## 2. Current architecture (as built)

### 2.1 Compiler side

`src/lsp/lint.rs` is **not** a toy linter. `analyze_inner` (`:67`) runs:

1. the real parser (`:73-75`) and returns real syntax spans (`:80-98`);
2. the legacy `SemanticAnalyzer` **and** the arena `SemanticArena` (`:106-118`);
3. the certified `OwnershipPass` with the same signature axis as the CLI
   (`:175-202`);
4. a stable sort by source position (`:205`).

Diagnostics are `ToolingDiagnostic` with a **UTF-16, 0-based** range, a stable
`code`, and a `source` (`src/lsp/analysis.rs:32-108`). This is exactly the
contract an IDE needs, and it already exists.

`src/lsp/symbols.rs` exposes real pipeline-backed operations:

| API | Line | Used by |
| --- | --- | --- |
| `complete` | `:40` | completion |
| `hover` | `:91` | hover |
| `definition` | `:136` | go-to-definition |
| `references` | `:242` | find references |
| `prepare_rename` | `:264` | rename precondition |
| `rename` | `:316` | rename edits |

`src/lsp_server.rs` (990 lines) already implements `initialize`, document sync,
completion, hover, definition, references, prepare-rename, rename, formatting,
code actions, and document symbols, plus a JSON-RPC stdio transport.

### 2.2 IDE side

`shahin_ide` is a Tauri 2 + React 19 + CodeMirror 6 desktop app.

* `ShahinCodeMirrorEditor.tsx` creates a CodeMirror state from
  `createShahinExtensions()` and reports the logical cursor.
* `shahinCodeMirror.ts:182` implements `completeShahin` — a **local lexicon
  prefix match** over a generated word list. There is no semantic analysis.
* `src-tauri/src/lib.rs` owns the workspace, file I/O, compiler discovery, the
  run path, and the problems panel. `extract_problems` (`:1086`) parses the
  compiler's **log text**; it does not receive diagnostics as data.
* `src-tauri/Cargo.toml` has **no dependency on the `shahin` crate**.

### 2.3 The gap, stated precisely

| Capability | Compiler has it | IDE uses it | Evidence |
| --- | --- | --- | --- |
| Parse/semantic/ownership diagnostics with code + UTF-16 range | **yes** (`src/lsp/lint.rs`) | **no** — it parses log text | `src-tauri/src/lib.rs:1086` |
| Completion from real symbols | **yes** (`symbols::complete`) | **no** — local lexicon only | `shahinCodeMirror.ts:182` |
| Hover with type/documentation | **yes** (`symbols::hover`) | **no** | — |
| Go-to-definition / references / rename | **yes** (`symbols::{definition,references,rename}`) | **no** | — |
| LSP stdio server | **yes**, but **unreachable** (no binary, no `main`) | **no** | `src/lsp_server.rs:561`; no `src/bin/lsp*` |
| Machine-readable check | **no** | **no** | no `--check` / `--json` in `src/main.rs` |
| Exact CLI log positions | **no** (DEBT-E2E-05/06) | reads the bad numbers | `docs/compiler/AO-E2E-SWEEP-01.md:250-278` |

The shortest true statement is: **the analysis exists; the transport does not.**

---

## 3. Blocking defects (P0) — fix before any wiring

These are read from the current source. Each one is a reason the current
`src/lsp_server.rs` must not be connected to the editor as-is.

### D1 — One expression yields two codes (measured)

`dx2_lsp_gates::type_mismatch_code` fails with `["E-TYPE", "E-SEMANTIC"]`.
Fix the arena/legacy merge key, not the test. Acceptance: `dx2` 12/12 and a new
unit test that pins exactly one diagnostic for this input.

### D2 — `textDocument/formatting` would delete the user's code

`handle_formatting` (`src/lsp_server.rs:329`) advertises a full-document edit.
`format_document` (`:464`) iterates lines, and at `:480-482` appends **only the
indent string**:

```rust
let indent = "  ".repeat(indent_level as usize);
formatted.push_str(&format!("{}\n", indent));
```

The trimmed line content is never appended. Applying this edit replaces the
document with whitespace. This is a data-loss defect, not a style defect.
**Action: stop advertising formatting immediately; do not implement a formatter
in this program** until a real one is designed and gated.

### D3 — Diagnostics are never published

`publish_diagnostics` (`:412`) is private and returns a vector. Both call sites
discard it:

```rust
let _ = self.publish_diagnostics(uri).await;   // :112 and :126
```

No `textDocument/publishDiagnostics` notification is written. The client would
never see a diagnostic.

### D4 — Notifications are answered as requests

`handle_request` (`:625`) treats `didOpen` / `didChange` / `didClose` like
requests and returns `{"id": null, "result": null}` (`:651-686`). LSP
notifications have no `id` and must not receive a response. This corrupts the
stream for strict clients.

### D5 — Code actions are fabricated

`handle_code_action` (`:351`) emits `title: "Fix: …"` with `edit: None` and
`command: None` (`:366-378`). Selecting one does nothing. Advertising it is a
lie to the user.

### D6 — Document symbols use byte lengths and an unnormalized keyword

`extract_symbols` (`:492`) matches `line.contains("داله")` (`:496`) and
`line.contains("متغير")` (`:521`). The lexer normalizes `ة → ه`, so a source
spelling `دالة` does not match `داله`. It also builds ranges with
`line.len()` (`:508`, `:512`) — **bytes**, not UTF-16 code units — so every
Arabic identifier produces an invalid or wrong range.

### D7 — Rename can write to the wrong file

`handle_rename` (`:308`) falls back to `file:///input.sha` when an edit URI
cannot be parsed. A cross-file rename could therefore apply edits to a synthetic
document instead of failing closed.

### D8 — Advertised but unimplemented capabilities

`initialize` (`:53-91`) advertises semantic tokens, range formatting, workspace
symbols, and three `executeCommand` commands. The dispatcher (`:625-958`) has no
handler for any of them; they fall into `-32601 Method not found` (`:948`).
Clients will call them and receive errors.

### D9 — No `shahin-lsp` binary

`LspTransport` (`:561`) has no `main`, no `[[bin]]` in `Cargo.toml`, and no
caller anywhere in `src/`. The server is compiled into the library and never
runs.

### D10 — No machine-readable check

`src/main.rs` has no `--check` and no `--json` (grep is empty). The IDE is
forced to parse Arabic log text, which is exactly the coupling the tooling
contract was built to remove.

### D11 — CLI diagnostics still lack code/position

DEBT-E2E-05 (arena error: no code, no position) and DEBT-E2E-06 (legacy error:
constant `1:1`) are open and measured in `docs/compiler/AO-E2E-SWEEP-01.md`.
The LSP channel already has the correct spans; the CLI log path does not.

---

## 4. Architecture decision — ADR-IDE-ARCH-01

### 4.1 Options considered

| Option | Shape | Verdict |
| --- | --- | --- |
| **A. Link `shahin` into `shahin_ide_lib`** | Tauri calls `shahin::lsp::*` directly | **Rejected.** Pulls the compiler crate (and its `build.rs`) into the app build: `build.rs` regenerates `crt_stub/*.obj` and `dummy_libs/*.lib` in the source tree and injects linker flags (`build.rs:243-298`). The app build would then require the LLVM toolchain and could mutate the compiler's tree. It also couples the IDE release cycle to the compiler's. |
| **B. Sidecar LSP server over stdio** | New `shahin-lsp` binary; Tauri spawns it and speaks JSON-RPC | **Chosen.** Isolates the build, reuses `src/lsp_server.rs`, works for VS Code/Neovim too, and keeps the compiler as the single source of truth. |
| **C. `--check --json` only** | Spawn `shahin --check --json file` per save | **Secondary.** Excellent for diagnostics and CI, but cannot serve completion/hover/definition. Kept as a fallback and as a cross-check oracle. |
| **D. Compile the compiler to WASM** | In-browser analysis | **Out of scope** for this program; size and LLVM dependency make it a separate project. |

### 4.2 Decision

Adopt **B**, with **C** as the diagnostics fallback and as the differential
oracle, and with **A explicitly forbidden** by the IDE build.

```text
CodeMirror 6  ──Tauri commands/events──  shahin_ide_lib (Rust)
                                               │  JSON-RPC over stdio
                                               ▼
                                        shahin-lsp.exe
                                               │  in-process calls
                                               ▼
                                   src/lsp::{lint,symbols,adapter}
```

### 4.3 Consequences

* The IDE build no longer needs `SHAHIN_LLVM_PREFIX`; only the sidecar does.
* The LSP server becomes a real product surface with its own protocol tests.
* The IDE must implement a small, well-tested JSON-RPC client and process
  supervisor (framing, correlation, cancellation, restart).
* Two consumers (`--check --json` and `shahin-lsp`) must agree; a differential
  gate enforces it.

### 4.4 Non-negotiable rules

1. The IDE never parses Arabic log text for diagnostics once the sidecar is
   ready. Log parsing remains only for the run pane (program output), which is a
   different problem.
2. The server advertises only methods it implements. No formatting, no code
   actions, no semantic tokens until each has a real implementation and a gate.
3. A missing or crashed sidecar degrades to the local lexicon and says so in the
   status bar. It never reports “no problems”.
4. Positions cross the boundary as UTF-16 code units, 0-based. Byte offsets stay
   inside the compiler.

---

## 5. Milestones

Each milestone has a single acceptance gate. A milestone is not “done” because
the code compiles.

### M0 — Baseline freeze (this review)

* Record the measured matrix in §1.2.
* Record the live Git state in §1.1.
* **Acceptance:** this document exists and its numbers are reproducible with the
  commands it names.

### M1 — Tooling contract hardening (compiler side)

**Goal:** make the existing analysis trustworthy and reachable.

| # | Work item | Acceptance |
| --- | --- | --- |
| M1.1 | Fix D1: collapse the duplicate arena/legacy diagnostic; align the legacy code taxonomy with `arena_code`. | `dx2` 12/12; new unit test pins one diagnostic for `5 + "مرحبا"`. |
| M1.2 | Document `check_for_lsp` honestly (it is the full pipeline, not “lint only”) and make it delegate to the same `lint::analyze` used by the server. | No second code path; doc comment matches behavior. |
| M1.3 | Add `shahin --check --json`. Schema: `{ "version": 1, "file": "...", "diagnostics": [{ "code", "severity", "message", "range": { "start": {"line","character"}, "end": {...} }, "source" }], "summary": {"errors","warnings"} }`. Exit 0 clean / 1 errors / 2 usage. | Golden tests for clean, syntax, type, ownership, and multi-error files; UTF-16 columns; no log parsing. |
| M1.4 | Add `src/bin/lsp.rs` + `[[bin]] name = "shahin-lsp"`. Implement `initialize`, `initialized`, `didOpen/didChange/didClose`, `publishDiagnostics`, `completion`, `hover`, `definition`, `references`, `prepareRename`, `rename`, `documentSymbol`, `shutdown`, `exit`. | New `tests/lsp_protocol.rs` drives the binary over stdio and asserts every method. |
| M1.5 | Fix D3/D4: notifications are not answered; diagnostics are pushed after open/change; `didClose` clears them. | Protocol test: `didOpen` produces exactly one `publishDiagnostics` with the right code/range; `didChange` clears stale errors. |
| M1.6 | Fix D2/D5/D7/D8: stop advertising formatting, code actions, semantic tokens, range formatting, workspace symbols, and execute commands; fail closed on an unparseable rename URI. | Protocol test: each unadvertised method returns `-32601`; a rename with a bad URI returns an error, not a synthetic edit. |
| M1.7 | Fix D6: document symbols come from `lsp::symbols`, with UTF-16 ranges and normalized identifiers. | Protocol test with `دالة`/`داله` and an Arabic identifier; ranges match UTF-16 lengths. |
| M1.8 | Robustness: malformed JSON → `-32700`; unknown method → `-32601`; a panic in analysis must not kill the server (catch and return an empty result); `shutdown` then `exit` terminates. | Protocol tests for each. |

**Exit criteria for M1:** `dx2` 12/12, `dx3` 13/13, `dx4` 12/12,
`tests/lsp_protocol.rs` green, `--check --json` goldens green.

### M2 — IDE transport (Tauri side)

**Goal:** a supervised, non-blocking client for `shahin-lsp`.

| # | Work item | Acceptance |
| --- | --- | --- |
| M2.1 | Sidecar resolution: `SHAHIN_LSP_BIN` → `target/<profile>/shahin-lsp.exe` → bundled resource. A bad explicit path is an error, never a silent fallback. | Unit test for each branch; a bad `SHAHIN_LSP_BIN` fails loudly. |
| M2.2 | Process supervisor: spawn, capture stderr, JSON-RPC framing (`Content-Length`), request IDs, timeouts, cancellation of stale requests, restart with backoff, kill tree on exit. | Mock server tests: framing, timeout, crash → restart, `didChange` coalescing. |
| M2.3 | Commands: `lsp_start`, `lsp_stop`, `lsp_status`, `lsp_did_open`, `lsp_did_change`, `lsp_did_close`, `lsp_completion`, `lsp_hover`, `lsp_definition`, `lsp_references`, `lsp_rename`, `lsp_symbols`. | `npm run test:tauri` green with the new units; commands are async and never block the UI thread. |
| M2.4 | Events: `lsp://diagnostics`, `lsp://status`, `lsp://log`. | Frontend receives diagnostics without polling. |
| M2.5 | Security: paths resolved inside the workspace; only the resolved sidecar is executed; no shell interpolation. | Tests for `..`, symlink escape, and a malicious `SHAHIN_LSP_BIN`. |

**Exit criteria for M2:** the backend can open a document, receive diagnostics,
ask for completion/hover/definition, and survive a forced server kill — all in
tests, with no editor UI yet.

### M3 — CodeMirror integration (frontend)

**Goal:** the user sees compiler truth in the editor.

| # | Work item | Acceptance |
| --- | --- | --- |
| M3.1 | Add `@codemirror/lint`; map UTF-16 ranges to CodeMirror offsets; diagnostics gutter/underline; severity mapping; empty list clears. | jsdom test: Arabic line, emoji, RTL — the underline lands on the identifier, not one unit off. |
| M3.2 | Completion: LSP source replaces the local lexicon when the server is ready; local lexicon is the fallback; Arabic normalization preserved; snippets only if the server sends them. | jsdom test: a user-declared symbol appears; server-down falls back; no duplicate items. |
| M3.3 | Hover tooltip with type/documentation; markdown sanitized. | jsdom test: hover on a parameter shows its type; no raw HTML injection. |
| M3.4 | Go-to-definition, references, rename. Rename applies a `WorkspaceEdit` as one transaction (single undo) after confirmation. | jsdom test: rename updates declaration + usages atomically; cancellation changes nothing. |
| M3.5 | Document symbols in an outline panel. | jsdom test: `دالة` and `داله` both appear once. |
| M3.6 | Status bar: `starting | ready | degraded | stopped`, last latency, and an explicit “analysis unavailable” message. | jsdom test: server down shows degraded, never “no problems”. |
| M3.7 | Debounce `didChange` (300 ms) and cancel stale requests. | Unit test: rapid typing produces one in-flight analysis, not N. |

**Exit criteria for M3:** manual E2E on a real file with a type error, an
ownership error, and a valid program; no duplicate diagnostics; no destructive
formatting (it is not offered).

### M4 — Compiler truth for CLI diagnostics

**Goal:** the run path and the analysis path tell the same story.

| # | Work item | Acceptance |
| --- | --- | --- |
| M4.1 | Close DEBT-E2E-05: the arena error block carries a stable code and a real range. | The probe program (`كلب` on lines 2 and 3) yields line 2 and line 3, not a banner without a position. |
| M4.2 | Close DEBT-E2E-06: the legacy path stops printing the constant `1:1`. | Same probe yields the true line/column on the legacy path. |
| M4.3 | DEBT-E2E-07: fix the double-encoded Arabic templates on the IDE-used path. | The arena banner is readable Arabic; `looks_mojibake` no longer fires on a normal error. |
| M4.4 | Differential gate: for a corpus of files, `--check --json` diagnostics equal the LSP diagnostics (same codes, same ranges). | New `tests/tooling_agreement.rs` green over the corpus. |

**Exit criteria for M4:** the problems panel can be fed by data, not by parsing,
and the two surfaces agree.

### M5 — Quality, performance, and robustness gates

| Area | Budget / gate |
| --- | --- |
| Diagnostics latency | p95 ≤ 150 ms for a 500-line file after a 300 ms debounce |
| Completion latency | p95 ≤ 100 ms |
| Hover latency | p95 ≤ 50 ms |
| Memory | sidecar RSS ≤ 200 MB on a 10k-line file |
| Robustness | mid-typing, unclosed string/comment, CRLF, BOM, emoji, RTL, 10k lines, empty file |
| Recovery | kill the sidecar mid-session → status degraded → automatic restart → diagnostics resume |
| Determinism | identical input produces identical diagnostic order and codes across 100 runs |
| No-compiler | IDE still edits, highlights, and runs local lexicon; status says analysis is unavailable |

**Acceptance:** a scripted E2E suite (headless where possible) plus a manual
checklist recorded with screenshots in the report.

### M6 — Packaging and documentation

* Bundle `shahin-lsp.exe` as a Tauri sidecar (`externalBin`), with a version
  handshake against `shahin --version`; refuse a mismatched pair.
* Update `shahin_ide/README.md`: remove the “not wired” limitation, document the
  architecture, env vars, failure modes, and the exact test commands.
* Update `docs/compiler/AO-E2E-SWEEP-01.md` for the closed debt items.
* Keep `ADR-IDE-ARCH-01` in this document as the decision record.

---

## 6. Test matrix

| Layer | Test | What it proves |
| --- | --- | --- |
| Compiler diagnostics | `dx2_lsp_gates` (12) | codes, UTF-16 ranges, dedupe, stale clearing, ownership spans |
| Completion | `dx3_completion_gates` (13) | real symbols, normalization, mid-typing fallback |
| Hover | `dx4_hover_probes` (12) | type/documentation, ranges, unknown symbol |
| LSP protocol | **new** `tests/lsp_protocol.rs` | framing, notifications, every method, errors, shutdown |
| CLI contract | **new** `--check --json` goldens | schema, exit codes, UTF-16, no log parsing |
| Agreement | **new** `tests/tooling_agreement.rs` | CLI and LSP agree on a corpus |
| IDE backend | `npm run test:tauri` | sidecar resolution, framing, timeouts, restart, security |
| IDE frontend | `npm test` + new LSP tests | offsets, RTL, fallback, rename transaction, status |
| Build | `npm run build` | TypeScript + Vite |
| E2E | scripted + manual | the user-visible acceptance list |

---

## 7. Risks and mitigations

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Wiring the server before D2/D3/D4 is fixed | high | data loss / no diagnostics | M1 is a hard gate; formatting is not advertised |
| Duplicate diagnostics from two semantic channels | high | trust loss | M1.1 + differential corpus gate |
| Full pipeline on every keystroke is too slow | medium | unusable editor | 300 ms debounce, cancellation, latency budget |
| Sidecar crash takes down analysis | medium | blank panel | supervisor + degraded status + restart test |
| Compiler `build.rs` leaks into the app build | medium | broken releases | ADR forbids option A; CI asserts no `shahin` dependency in `src-tauri` |
| Windows process/pipe handling | medium | hangs | reuse `kill_process_tree`; timeouts on every read |
| Arabic/RTL offset bugs | medium | wrong underline | UTF-16 conversion tests with Arabic + emoji + RTL |
| Rename writes the wrong file | low | corruption | fail closed on bad URIs; workspace containment test |
| Environment cannot link MSVC tests | known | CI friction | document the GNU target command; fix the env separately |

---

## 8. Sequencing

```text
M0 (done)
  └─ M1.1 ─ M1.2 ─ M1.3 ─┬─ M1.4 ─ M1.5 ─ M1.6 ─ M1.7 ─ M1.8 ─ M2
                          └─ M4.1 ─ M4.2 ─ M4.3 ─ M4.4
M2 ─ M3 ─ M5 ─ M6
```

M1.3 (`--check --json`) can start in parallel with M1.1 because it uses the same
`lint::analyze`; M4 depends on M1.3 and can run alongside M2/M3.

---

## 9. First executable slice (recommended next work)

This is the smallest sequence that produces user-visible value without touching
the unsafe parts of the server.

1. **Fix D1** in `src/lsp/lint.rs`: make the merge key node/span-based (or align
   the legacy code to the arena code) and add a unit test that pins exactly one
   `E-TYPE` for `5 + "مرحبا"`. Gate: `dx2` 12/12.
2. **Disable D2/D5/D8** in `src/lsp_server.rs`: stop advertising formatting,
   code actions, semantic tokens, range formatting, workspace symbols, and
   execute commands; make `format_document` unreachable. Gate: a protocol test
   that each is `-32601`.
3. **Add `--check --json`** (`src/main.rs`) over `lint::analyze`, with four
   golden files. Gate: exit codes and schema.
4. **Add `src/bin/lsp.rs`** and `[[bin]] shahin-lsp`, then fix D3/D4 (push
   diagnostics, do not answer notifications). Gate: `tests/lsp_protocol.rs`
   initialize → didOpen → publishDiagnostics → shutdown.
5. **Only then** start M2 (Tauri supervisor) and M3 (CodeMirror lint source).

No Git write is part of this slice.

---

## 10. Explicit non-claims

This plan does **not** claim that:

* the LSP server is usable today (it is unreachable and has the P0 defects above);
* `src/lsp` diagnostics are free of duplicates (D1 is measured);
* the CLI produces correct positions (DEBT-E2E-05/06 are open);
* the IDE currently performs semantic analysis (it does not);
* formatting, code actions, or semantic tokens work (they do not);
* the full compiler test suite is green on the current tree (it was not re-run
  in this review);
* any security property is verified.

The only measured green results are the rows in §1.2, and only under the
commands and environment stated there.

---

## 11. Execution update — 2026-11-03 (direct workstation verification)

This update supersedes the stale statements above that D3/D4 remain unfixed.
It does not claim the LSP is yet reachable from the IDE; no standalone sidecar
binary or Tauri process integration was added in this slice.

### Implemented in the current working tree

* Fixed the `ArenaToMir::siblings_around_escape` call site to match the current
  method signature. This removed a real Rust compile error that blocked test
  compilation on the active tree.
* Kept formatting unadvertised and its handler inert; no unsafe text rewrite is
  exposed as a supported LSP capability.
* JSON-RPC notifications now return no response frame. The stdio loop skips
  null notification results rather than emitting an invalid response.
* Added an outbound notification queue to `LspServer`. `didOpen` and `didChange`
  publish `textDocument/publishDiagnostics`; empty diagnostics are sent to clear
  stale markers. `didClose` publishes an empty diagnostics list.
* Rename URI parsing now fails closed instead of silently redirecting invalid
  document URIs to `file:///input.sha`.
* Added a lifecycle test covering notification response suppression and
  diagnostic publication/clearing for open, change, and close.
* Extracted a generic async transport loop and added an in-memory stdio framing
  test. A real `Content-Length`-framed `didOpen` now proves that exactly one
  server-originated `publishDiagnostics` notification is written, with no
  JSON-RPC response frame for the notification.
* IDE execution now defaults to Legacy; Arena remains an explicit opt-in until
  semantic parity is established. The UI state and Tauri fallback agree.
* Removed ineffective standard-library copying into each run scratch directory;
  the compiler now resolves stdlib from an explicit override, packaged binary
  layout, or compile-time manifest root.

### Verification performed on the connected Windows workstation

| Gate | Result |
| --- | ---: |
| `lsp_server::tests` | 4/4 passed |
| `dx2_lsp_gates` | 12/12 passed |
| `dx3_completion_gates` | 13/13 passed |
| `dx4_hover_probes` | 12/12 passed |
| `stdlib_loader::tests` | 1/1 passed |
| `cargo check` for Tauri (Windows GNU target) | passed |
| `npm test` | 45/45 passed |
| `npm run build` | passed; 593 KB JS chunk warning |
| Full library tests | 1981 passed, 0 failed, 7 ignored |
| Full `shahin` binary tests | 27 passed, 0 failed |
| CLI argument tests | 5/5 passed |

The full-file `rustfmt --check` on `arena_to_mir.rs` still reports pre-existing
formatting drift elsewhere in that large file; it was not reformatted wholesale
to avoid unrelated churn. The modified call site was aligned manually.

### Remaining hard gates

* Build and exercise a standalone `shahin-lsp` process over real stdin/stdout;
  current transport tests prove framing and notification emission, not a complete
  editor initialize/open/change/shutdown handshake.
* Add a direct negative test for invalid rename URIs.
* Finish CLI `--check --json`, tooling agreement, and Tauri sidecar wiring.
* Run the full integration-test and ownership regression suites after this slice.
* Complete the canonical lexicon decision and its compiler/IDE parity tests.

No commit, reset, cleanup, or deletion was performed. The pre-existing working
 tree and other active jobs were preserved.
