# AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (written after read-only baseline measurement, before any
production-code change for this slice).
**Slice:** #30 — unification of the consumption diagnostic surface
(use-after-move identity across Legacy and Arena; declaration of the gate
layer).
**Date:** 2026-12-29.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.
**P4 is not closed (M3 part 2 / S5 remains); P5 has not started.**

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements on 2026-12-29 against
the clean tree at HEAD `002df1151a5db016d1d6352b70e721ef31b00699` (branch
`tmp-linux-check`, `git status --short` empty), using the pre-built probe
binary `shahin_baseline.exe` (SHA-256
`53a7b7c1ef3790ea96be78cf6ceb0262f958aa581fe07f3f976f03cdcd3720c8`),
script `probe_b30.py`, captured output `probe_b30_out.txt` (SHA-256
`caac3ffeaa73ca25f63b444ad28cb6e3e16ce2e64347d42b6750ceed23f36439`).
No production file was touched and no `cargo` command was run for these
measurements (another agent's `cargo` processes were active at the time;
re-checked immediately before any later `cargo` invocation).

Probe programs (exact sources in `probe_b30.py`):
`p1_condmove` (conditional move then use), `p2_direct` (direct move then
use), `p3_double_rel` (double `مصفوفة_حرر`), `p4_field` (move `ز.اول` then
`اطبع(ز.اول)`), `f3_array` (`مصفوفة_أضف_نقل(م, ق)` then `اطبع(ق)`), `loop`
(move of an outer value inside `طالما`), `partwholeuse` (move `ع.ا` then
`اطبع(ع)`), `partwholemove` (move `ع.ا` then `متغير ك = ع`), `partial_sibling`
(move `ع.ا` then read `ع.ب`).

### Baseline findings (pre-change, measured)

- **B1 — the consumption surface is split today.** Measured code per surface:

  | probe | Legacy CLI (`--dump-gate-report`) | Arena CLI (`--arena`) | `--check --json` (default = `--arena`) |
  |---|---|---|---|
  | `p1_condmove` | gate `[OGA-UAM-USE]` only | `- [E-USE-AFTER-MOVE] … (السطر 6، العمود 14)` | `E-USE-AFTER-MOVE` (line 5, char 9) |
  | `p2_direct` | `[errorE30003] خطأ ملكية: استخدام متغير منقول (Moved Value) 'س'` | `- [E-USE-AFTER-MOVE] لا يمكن استخدام المتغير «س» بعد نقله (استخدام بعد النقل). (السطر 4، العمود 14)` | `E-USE-AFTER-MOVE` (line 3, char 9) |
  | `p4_field` | `[errorE30003] … 'ز' — استُخدم في تعليمة إسناد … بعد نقله سابقًا` | `- [E-OWNERSHIP] الحقل 'اول' منقول ولا يمكن استخدامه (السطر 5، العمود 14)` | `E-OWNERSHIP` (line 4, char 9) |
  | `f3_array` | `[errorE30003] … 'ق' — مُرِّر وسيطًا لنداء … بعد نقله سابقًا` | `NLL validation failed on Arena MIR:` + `- [E-USE-AFTER-MOVE] خطأ ملكية: … 'ق' …` (rc=1) | rc=0, `[]` |
  | `loop` | `[errorE30003] نقل داخل جسم حلقة: قيمة المتغير 'س' …` | `- [E-OWNERSHIP] نقل داخل جسم حلقة: … (العقدة 6)` | `E-OWNERSHIP` (line 0, char 0) |
  | `p3_double_rel` | gate `[OGA-UAM-USE] array release at block 3 is followed by a second explicit release in block 4` (rc=1) | walk accept + same gate reject (rc=1) | rc=0, `[]` |
  | `partwholeuse` | `[errorE20004] النوع 'ز' لا يطبق السمة 'قابل_للطباعة'…` | semantic error (rc=1) | `E-SEMANTIC` (4,4) + `E-OWNERSHIP` (4,9) |
  | `partwholemove` | `[errorE30001] لا يمكن استخدام الحقل 'ع.' لأنه تم نقله في 5:5-5:5` | `- [E-OWNERSHIP] لا يمكن استخدام 'ع' كاملاً بعد نقل حقل منه (السطر 5، العمود 21)` | `E-OWNERSHIP` (4,14) |
  | `partial_sibling` | accept rc=0 | accept rc=0 | rc=0 `[]` |

- **B2 — the gate layer is a separate namespace and is protected.** On
  `p1_condmove`/`p3_double_rel` the refusing authority is the ownership gate:
  `[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed`,
  `[GATE-DIAG] [OGA-UAM-USE] …`, `[OWNERSHIP GATE] REJECT` +
  `  - [OGA-UAM-USE] …`. D-2 §6 declares `OGA-*` fixed identity codes in a
  different namespace ("لا تُترجم ولا تُعاد صياغتها"); R2/M6 forbids modifying
  `src/ownership_gate.rs` (and `ownership_pass.rs` / `ast_to_mir.rs` /
  `arena_to_mir.rs`).
- **B3 — two `OwnershipPass` messages fall through `classify()` to `Other`.**
  The pass (`src/ownership_pass.rs:1772`) emits
  `الحقل '{}' منقول ولا يمكن استخدامه` and (`:311`)
  `نقل داخل جسم حلقة: قيمة المتغير '{name}' تُنقل في كل تكرار، فاستعماله في
  التكرار التالي استعمالٌ لقيمة منقولة (العقدة {})`. Neither matches the
  current `UseAfterMove` triggers (`"UseAfterMove"`, `"استخدام متغير منقول"`,
  `"بعد نقله"`), so both classify as `Other` → `E-OWNERSHIP`. The Legacy
  routes already emit `errorE30003` for the same facts (semantic
  `OWN_USE_AFTER_MOVE`, `src/semantic/mod.rs:2802,2992,3912,6637`; MIR/NLL
  `src/nll.rs` / `ast_to_mir.rs:599`). The pass is frozen by M6, so the
  alignment must happen in the classifier/identity owner.
- **B4 — one identity owner, several renderers.** `OwnershipDiagKind::code()`
  (`src/ownership_context.rs:44-53`) is consumed by: Arena bullets
  (`src/main.rs:2100-2107`), Arena NLL lines
  (`src/main.rs:2318-2322`, `classify(&message).code()`), and the LSP /
  `--check --json` ownership channel (`src/lsp/lint.rs:340-362` →
  `od.code()`). `ast_to_mir.rs:597-599` already maps `UseAfterMove` to
  `OWN_USE_AFTER_MOVE` (`E30003`, `src/diagnostic.rs:486`);
  `DiagnosticRenderer` prints Legacy as `[error<code>]`
  (`src/diagnostic_renderer.rs:131-134`). `--check --json` schema version 1
  emits exactly `code`, `severity`, `message`, `range`, `source`
  (`src/main.rs:536-545,549-554`), pinned by
  `tests/p4_s1_lsp_contract_controls.rs:545-614`. `OwnershipDiagnostic` has 3
  fields (`message`, `node`, `kind`) and is constructed literally in
  `tests/phase4_ownership_display.rs:191-195`; `ToolingDiagnostic` has no
  `message_key` field.
- **B5 — pin inventory measured.** `tests/*.rs` contains the old kebab
  identity in 10 files: `phase4_ownership_display.rs`,
  `tooling_agreement.rs`, `dx2_lsp_gates.rs`, `ownership_security_master.rs`,
  `arena_loop_scope_drop.rs`, `arena_nll_partial_drop_coverage.rs`,
  `p2_s1_collections_controls.rs`, `b26_remaining_obstacles_controls.rs`
  (C03), `b27_ownership_census_controls.rs` (M02/M03/M06/B05/A05), and
  `b28_ownership_defects_controls.rs` (F3 + `collect_codes`).
  `b27`/`b28::collect_codes` recognize `errorE`+5 digits and `OGA-`/`E-`-prefixed
  codes but **not** bare `E`+5 digits (`E30003`), so they must learn the
  canonical token. `tests/ownership_security_master.rs` expects
  `E-USE-AFTER-MOVE` at lines 117/189/196/203/349 and `E-OWNERSHIP` at
  131/246/253/311/356; after B3, 131/246/356 become `E30003` while 253
  (whole-struct-after-partial, `ownership_pass.rs:1514`) and 311 (dangling
  return) remain `E-OWNERSHIP`. `tests/m5_diagnostic_surface_baseline.rs`
  ignores `[OGA-` bullets and counts legacy-only diagnostics; its thresholds
  are untouched.
- **B6 — boundaries measured today:** `partwholemove` Arena/JSON stay
  `E-OWNERSHIP` (message `لا يمكن استخدام 'ع' كاملاً بعد نقل حقل منه`,
  pinned by `phase4_ownership_display.rs:189-199`); `partwholeuse` JSON stays
  `E-SEMANTIC` + `E-OWNERSHIP`; `partial_sibling` stays accepted on both
  routes; `p3_double_rel` stays a gate-only `OGA-UAM-USE` refusal with JSON
  `rc=0, []`; `f3_array` JSON stays `rc=0, []`.
- **B7 — D-2 contract state:** identity is `code` + `message_key`
  (`SH-UNIFICATION-01-D2-DIAGNOSTIC-IDENTITY-CONTRACT.md` §1, §5, §6, §8);
  `E30003 = OWN_USE_AFTER_MOVE` is the existing ownership number for
  use-after-move; `E30013`–`E39999` remain the pool for future ownership
  numbers; `OGA-*` is a fixed distinct namespace. No `message_key` exists yet
  on any ownership type; no test asserts `code` + `message_key` yet.
- **B8 — scope guard:** production-code change is limited to
  `src/ownership_context.rs` (identity, classifier, `message_key`). Optional
  comment-only sync in `src/lsp/lint.rs:10`. No change to
  `src/ownership_pass.rs`, `src/ownership_gate.rs`, `src/ast_to_mir.rs`,
  `src/arena_to_mir.rs`, `src/main.rs`, `src/semantic*`,
  `src/diagnostic.rs`, `src/diagnostic_renderer.rs`, `src/lsp/analysis.rs`,
  `src/lsp/adapter.rs`, or any LSP wire schema. Tests/docs/catalog are
  updated in the same slice. P4 stays open; P5 untouched; `CAUTION` stays.

## 1. Contract (frozen)

### 1.1 One consumption code: `E30003`

- `OwnershipDiagKind::UseAfterMove::code()` returns `"E30003"` (the existing
  `error_codes::OWN_USE_AFTER_MOVE`, `src/diagnostic.rs:486`) instead of the
  ad-hoc `"E-USE-AFTER-MOVE"`. No new code number is allocated; no
  `src/diagnostic.rs` edit.
- Every surface that renders an ownership consumption finding carries the
  same code token `E30003`:
  - Legacy semantic: `[errorE30003]` (renderer unchanged).
  - Legacy MIR/NLL: `[errorE30003]` (already true; pinned).
  - Arena walk bullet: `- [E30003] … (السطر L، العمود C)`.
  - Arena NLL validation line: `  - [E30003] خطأ ملكية: …` (via
    `classify(…).code()` at `main.rs:2318-2322`; `main.rs` unchanged).
  - `--check --json` and LSP `publishDiagnostics`: `code: "E30003"` (Stage 3
    `ownership_diag_to_tooling` already calls `od.code()`).
- Renderer difference preserved and declared: Legacy prints
  `[errorE30003]` (severity + code) while Arena prints `[E30003]`; the
  embedded code string is `E30003` on both. `DiagnosticRenderer` is not
  modified.

### 1.2 Classifier expansion (bounded; pass untouched)

- `OwnershipDiagKind::classify` keeps its order (partial move first, then
  use-after-move, then borrow/dangling/unknown, else `Other`) and gains
  exactly two triggers on the `UseAfterMove` arm:
  - `"نقل داخل جسم حلقة"` — the loop-body move message emitted by
    `ownership_pass.rs:311` (and the legacy semantic loop check with the same
    wording);
  - `"منقول ولا يمكن استخدامه"` — the moved-field message emitted by
    `ownership_pass.rs:1772` (`الحقل '{}' منقول ولا يمكن استخدامه`).
- Deliberately NOT matched: `"بعد نقل حقل منه"` (whole struct after a field
  move, `ownership_pass.rs:1514`) stays `Other`/`E-OWNERSHIP`; the
  `UseAfterPartialMove` arm stays `E-USE-AFTER-PARTIAL-MOVE`; borrow,
  dangling and unknown-name families are unchanged.
- `display_message` behavior is unchanged: the two new messages contain no
  `variable: "…"` / `SymbolId(…)` marker, so the existing fallback returns
  the producer's own Arabic message verbatim (no invented variable name, no
  `Debug` repr, no fabricated position). `ownership_pass.rs` is not edited.
- Resulting measured surface after this contract (to be confirmed by
  controls):
  - `p2_direct`: Legacy `[errorE30003]`; Arena `[E30003]`; JSON/LSP `E30003`.
  - `p4_field`: Legacy `[errorE30003]`; Arena `[E30003]`; JSON/LSP `E30003`.
  - `loop`: Legacy `[errorE30003]`; Arena `[E30003]`; JSON/LSP `E30003`.
  - `f3_array`: Legacy `[errorE30003]`; Arena NLL line `[E30003]`.
  - `p1_condmove`: Legacy gate `[OGA-UAM-USE]` (see §1.4); Arena `[E30003]`;
    JSON/LSP `E30003`.
  - `partwholemove`: Legacy `[errorE30001]`; Arena `[E-OWNERSHIP]`;
    JSON/LSP `E-OWNERSHIP` (unchanged).

### 1.3 Diagnostic key `message_key` (D-2 identity, internal in this slice)

- Add `pub fn message_key(self) -> &'static str` to `OwnershipDiagKind`
  only. No new field on `OwnershipDiagnostic` (keeps the 3-field literal in
  `tests/phase4_ownership_display.rs` and avoids wire changes).
- Frozen keys (ASCII kebab-case, valid once landed per D-2 §8):
  `UseAfterMove → "use-after-move"`, `UseAfterPartialMove →
  "use-after-partial-move"`, `BorrowConflict → "borrow-conflict"`,
  `DanglingReference → "dangling-reference"`, `UnknownName →
  "unknown-name"`, `Other → "ownership-other"`.
- `message_key` is NOT added to the JSON/LSP wire in #30: schema version 1
  stays exactly `code/severity/message/range/source`; `ToolingDiagnostic` is
  unchanged. Wire exposure is deferred to M5/R5 (declared boundary §5).

### 1.4 Gate layer decision (written, in `SECURITY_MODEL.md`)

- The gate-layer codes `OGA-UAM-USE` and `OGA-UAM` remain unchanged and are
  never translated (D-2 §6; `ownership_gate.rs` frozen by M6). They identify
  gate obligation failures, not the shared ownership model's consumption
  diagnostic.
- `SECURITY_MODEL.md` "Diagnostic Code Ownership" is updated: the
  consumption/use-after-move identity is `E30003` on every surface; the
  `OGA-*` gate diagnostics are a separate fixed namespace; the difference is
  intentional and documented (satisfying `P0_GATE_DECISION_B28.md` §5
  condition 3 together with the unification above).
- `CAUTION` is not lifted: conditions 1 (independent security review), 2
  (adversarial/fuzz), and 4 (signed/reproducible release) of
  `P0_GATE_DECISION_B28.md` §5 remain unmet.

### 1.5 Compatibility and pin updates (explicit, same slice)

- R5 compatibility map documented in RESULTS/prereg: old
  `E-USE-AFTER-MOVE` → `E30003` for LSP/JSON clients; no other code changes.
  Stage 1/2 helpers in `src/lsp/lint.rs` (`stable_semantic_code`,
  `arena_code`) are not rewritten in #30 (no ownership result flows through
  them; Stage 2 skips Legacy `DiagnosticCategory::Ownership`). Optional
  comment update at `lint.rs:10` only.
- Pinned tests updated only where the canonical code changed (no threshold
  relaxed):
  - `tests/phase4_ownership_display.rs` — expected engine/editor/CLI code
    `E30003`; add `message_key == "use-after-move"` assertion; keep the
    `Other`/`E-OWNERSHIP` passthrough test unchanged.
  - `tests/tooling_agreement.rs` — corpus expected code `E30003`.
  - `tests/dx2_lsp_gates.rs` — `use_after_move_positioned` code `E30003`.
  - `tests/ownership_security_master.rs` — expected codes: 117/189/196/203/349
    and newly-classified 131 (loop) / 246,356 (moved field) → `E30003`;
    253 (whole struct after partial) and 311 (dangling return) stay
    `E-OWNERSHIP`; boundary codes stay unchanged.
  - `tests/arena_loop_scope_drop.rs` — `[E30003]` + `بعد نقله`, no Debug repr.
  - `tests/arena_nll_partial_drop_coverage.rs` — Arena marker `E30003`;
    Legacy marker `OGA-UAM-USE` unchanged.
  - `tests/p2_s1_collections_controls.rs` — walk filter `E30003`.
  - `tests/b26_remaining_obstacles_controls.rs` C03 — Legacy `[OGA-UAM-USE]`
    and no `[E30003]`; Arena `[E30003]` and no `[OGA-UAM-USE]`.
  - `tests/b27_ownership_census_controls.rs` — arena rows M02/M03/B05/A05 →
    `E30003`; M06 arena → `E30003` (legacy `errorE30003` unchanged); M10/B09
    stay `E-OWNERSHIP`; `collect_codes` learns bare `E`+5 digits (e.g.
    `E30003`) without changing `errorE`/`OGA-`/`E-` handling; census totals
    unchanged (40/26/0/0/0/66).
  - `tests/b28_ownership_defects_controls.rs` — F3 arena expected `E30003`
    (legacy `errorE30003` unchanged); per-line code assertion `E30003`;
    `collect_codes` learns bare `E`+5 digits.
- Negative assertions in `tests/ao_arena_ref_reuse_liveness.rs`,
  `tests/d8_element_path_evidence.rs`, and `tests/cli_1b_c2_record_sync.rs`
  stay valid (no new finding appears on those accepted programs; verified by
  the full chain). `tests/m5_diagnostic_surface_baseline.rs`,
  `tests/p4_s1_lsp_contract_controls.rs`, `tests/e30003_diagnostic_cells.rs`,
  `tests/ownership_adversarial.rs`, `tests/stdlib_*`,
  `tests/ownership_signature_axis.rs`, `tests/e10_collection_contracts.rs`
  are not edited; all must stay green.

### 1.6 Out of scope (declared, measured; not relaxed)

- `E-USE-AFTER-PARTIAL-MOVE` (`UseAfterPartialMove`) is untouched (D-8 open
  item).
- `Other`/`E-OWNERSHIP` remains for unrecognised engine messages, including
  the whole-struct-after-field-move message (`ownership_pass.rs:1514`) and
  the Arena dangling-return message (B27 M10/B09 remain `E-OWNERSHIP`).
- Gate layer `OGA-UAM-USE` / `OGA-UAM` and `ownership_gate.rs` untouched.
- Legacy `errorE30001` (cannot move) and `errorE20004` (trait) unchanged.
- No JSON/LSP schema change, no `message_key` on the wire, no new
  `ErrorCode`, no `src/main.rs` change.
- No P4 closure, no S5 work, no P5 certification, `CAUTION` remains.

## 2. Planned controls (frozen; ≥10; both routes; debug + release)

New file `tests/b30_consumption_diag_unification_controls.rs`, spawning the
real `shahin` binary for CLI/JSON controls and calling
`shahin::lsp::lint::analyze` / `OwnershipDiagKind` directly for engine/LSP
controls. Every CLI control asserts exit status, fail-closed `output.exe`
absence on rejection, and code presence/absence case-sensitively.

1. `b30_legacy_semantic_uam_is_e30003` — `p2_direct` Legacy:
   `[errorE30003]` present, `[E-USE-AFTER-MOVE]` absent, rc=1, no artifact.
2. `b30_arena_walk_uam_is_e30003` — `p2_direct` Arena: `- [E30003]` bullet
   with `لا يمكن استخدام المتغير «س» بعد نقله` and position
   `(السطر 4، العمود 14)`, `[SH-UNI-WALK] verdict=reject diags=1`,
   `[E-USE-AFTER-MOVE]` absent, rc=1, no artifact.
3. `b30_conditional_gate_layer_stays_oga_and_arena_is_e30003` — `p1_condmove`:
   Legacy `[OGA-UAM-USE]`, `code=OGA-UAM name=use-after-move status=Failed`,
   `[GATE-REPORT] verdict=Reject`, no `E30003`/`E-USE-AFTER-MOVE`; Arena
   `[E30003]` and no `[OGA-UAM-USE]`; rc=1 both.
4. `b30_field_use_after_partial_move_is_e30003_on_both_routes` — `p4_field`:
   Legacy `[errorE30003]`; Arena `[E30003]` with verbatim message
   `الحقل 'اول' منقول ولا يمكن استخدامه (السطر 5، العمود 14)`; no
   `E-OWNERSHIP`; rc=1 both.
5. `b30_loop_move_is_e30003_on_both_routes` — `loop`: Legacy `[errorE30003]`
   with `نقل داخل جسم حلقة`; Arena `[E30003]` with the same verbatim
   message and no `E-OWNERSHIP`; rc=1 both.
6. `b30_array_call_argument_nll_line_is_e30003` — `f3_array`: Legacy
   `[errorE30003]`; Arena `NLL validation failed on Arena MIR:` +
   `  - [E30003] خطأ ملكية:` and no `E-USE-AFTER-MOVE`; rc=1 both.
7. `b30_check_json_identity_is_e30003_on_both_routes` — `--check --json` on
   `p1_condmove`/`p2_direct`/`p4_field`/`loop`: default and `--arena`
   diagnostics byte-identical, each `code == "E30003"`, rc=1, no old code;
   in-process LSP `analyze` yields the same `(code, range)` multiset with
   `E30003`.
8. `b30_check_json_schema_v1_is_unchanged` — `--check --json` on
   `p2_direct`: `version == 1`, diagnostic keys exactly
   `{code, severity, message, range, source}`, no `message_key` anywhere,
   UTF-16 range start `(3, 9)`, severity `"error"`.
9. `b30_identity_table_codes_and_message_keys` — engine table: all six kinds
   return exact `code()` and `message_key()` pairs (`UseAfterMove` → `E30003`
   / `use-after-move`; boundaries `E-USE-AFTER-PARTIAL-MOVE`,
   `E-BORROW-CONFLICT`, `E-DANGLING-REFERENCE`, `E-UNKNOWN-NAME`,
   `E-OWNERSHIP` with their frozen kebab keys); keys are ASCII kebab-case.
10. `b30_classifier_expansion_and_negative_boundary` — `classify` maps the
    exact `ownership_pass.rs:1772` field message and `:311` loop message to
    `UseAfterMove` (`E30003`), with `display_message` returning the raw
    message unchanged (no `{`, no `SymbolId`); negative:
    `لا يمكن استخدام 'س' كاملاً بعد نقل حقل منه` stays `Other`/`E-OWNERSHIP`,
    `UseAfterPartialMove { variable: "س" }` stays `UseAfterPartialMove`/
    `E-USE-AFTER-PARTIAL-MOVE`, borrow/dangling/unknown fixtures unchanged.
11. `b30_partial_and_whole_boundaries_remain_e_ownership` — `partwholemove`:
    Legacy `[errorE30001]`, Arena `[E-OWNERSHIP]` with
    `كاملاً بعد نقل حقل منه`, JSON `E-OWNERSHIP` both routes; `B09`-shape
    dangling return: JSON `E-OWNERSHIP` both routes; `partial_sibling`
    accepted rc=0 on both routes with empty JSON diagnostics.
12. `b30_old_code_absent_from_every_consumption_surface` — over the probe
    corpus (`p1`, `p2`, `p3`, `p4`, `f3`, `loop`, `partwholeuse`,
    `partwholemove`, `partial_sibling`), neither CLI route, nor JSON stdout,
    nor LSP `analyze` ever contains `E-USE-AFTER-MOVE`; `E30003` appears on
    every UAM-bearing surface listed in §1.2.
13. `b30_fail_closed_no_artifact_on_every_e30003_refusal` — for `p1`, `p2`,
    `p4`, `f3`, `loop` on both routes: rc != 0 and no `output.exe` left in
    the workspace.

Run plan: `cargo test --offline --test b30_consumption_diag_unification_controls -j 2`
in debug and `--release` (13/13 each); plus the updated pinned files
(§1.5) in debug and release; report counts from `test result:` lines only.

## 3. Planned mutation gate (frozen; ≥3; killed + byte-identical restore)

Catalog: `tools/mutations/b30-consumption-diag-unification-2026-12-29.json`
(written before production edits; anchors verified with `--verify-only`
after implementation, before running). Runner: `tools/source_mutation_gate.py`.

1. `b30-use-after-move-code-kept-kebab` — `src/ownership_context.rs`:
   `UseAfterMove => "E30003"` reverted to `"E-USE-AFTER-MOVE"`; killer
   `b30_arena_walk_uam_is_e30003`.
2. `b30-classify-field-message-not-uam` — remove the
   `منقول ولا يمكن استخدامه` trigger; killer
   `b30_field_use_after_partial_move_is_e30003_on_both_routes`.
3. `b30-classify-loop-message-not-uam` — remove the
   `نقل داخل جسم حلقة` trigger; killer
   `b30_loop_move_is_e30003_on_both_routes`.
4. `b30-classify-widens-whole-struct-boundary` — add a
   `بعد نقل حقل منه` trigger to the `UseAfterMove` arm; killer
   `b30_classifier_expansion_and_negative_boundary`.
5. `b30-message-key-drifted` — `"use-after-move"` changed to
   `"e-use-after-move"`; killer
   `b30_identity_table_codes_and_message_keys`.
6. `b30-display-invents-wording-for-field-and-loop` — the
   `display_message` extraction-failure fallback returns a fabricated generic
   sentence instead of `self.message.clone()`; killer
   `b30_field_use_after_partial_move_is_e30003_on_both_routes`.

Gate passes only when 6/6 mutations are KILLED by a named test and every
source file is restored byte-for-byte (SHA-256 equal to pre-run, checked by
the runner's `finally`).

## 4. Full-chain and closure rules

- Before any `cargo`: re-check
  `Get-CimInstance Win32_Process -Filter "Name='cargo.exe' OR Name='rustc.exe'"`
  and wait until no other agent's cargo/rustc is active; never run cargo
  concurrently with other agents; never edit their files; never
  `git add -A`/reset/checkout/stash broadly.
- After implementation: `--verify-only` mutation anchors 6/6 OK → controls
  debug+release 13/13 → updated pinned tests debug+release → mutation gate
  `--run` 6/6 killed, restore byte-identical → full debug chain and full
  release chain (from `test result:` lines, avoid inheriting stale
  `CARGO_TARGET_DIR`); sensitive targets must stay green:
  `m5_diagnostic_surface_baseline`, `stdlib_unsupported_boundary`,
  `stdlib_authority_axis`, `ownership_signature_axis`,
  `e10_collection_contracts`, `p2_s1..s4_controls`,
  `b26_remaining_obstacles_controls` (C03/C04),
  `b27_ownership_census_controls`, `b28_ownership_defects_controls`,
  `e30003_diagnostic_cells`, `tooling_agreement`, `phase4_ownership_display`,
  `ownership_adversarial`, `arena_nll_partial_drop_coverage`,
  `p4_s1_lsp_contract_controls`, `ao_g2_diag_diff_10_rows`.
- Closure docs: `docs/compiler/RESULTS_B30_CONSUMPTION_DIAG_UNIFICATION.md`
  + `MILESTONE_B30.md` (root); update `docs/compiler/STATUS.md`, `TODO.md`,
  `docs/MASTER_EXECUTION_PLAN.md`, `SECURITY_MODEL.md`,
  `BOUNDARIES_E1_E2_B29.md` (E2.5), and add an addendum to
  `P0_GATE_DECISION_B28.md` (condition 3 addressed; `CAUTION` stays). Freeze
  snapshot with `diff_count=0` and `VERIFY_OK` recorded in RESULTS/MILESTONE.
  Every document repeats `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`
  and that P4 remains open (S5/M3 part 2) and P5 has not run.
- Local commit and push each require a separate explicit authorization; commit
  only the #30 paths.

## 5. Declared boundaries (frozen, measured; not relaxed)

- `E-USE-AFTER-PARTIAL-MOVE` remains the code for `UseAfterPartialMove`
  (D-8 open item) — not unified in #30.
- `Other`/`E-OWNERSHIP` remains for unrecognised engine messages, including
  whole-struct-after-field-move (`ownership_pass.rs:1514`) and the Arena
  dangling-return refusal (B27 M10/B09) — measured unchanged.
- Gate layer `OGA-UAM-USE` / `OGA-UAM` is a separate fixed namespace
  (D-2 §6) and stays visible on Legacy gate-only refusals (e.g.
  `p1_condmove`, `p3_double_rel`); this is intentional and documented in
  `SECURITY_MODEL.md`. `src/ownership_gate.rs` / `src/ownership_pass.rs` /
  `src/ast_to_mir.rs` / `src/arena_to_mir.rs` are untouched (M6).
- Legacy renderer prints `[errorE30003]`, Arena prints `[E30003]`; the code
  token `E30003` is identical — renderer difference preserved.
- `message_key` is internal to `OwnershipDiagKind` in this slice; JSON/LSP
  wire schema version 1 is unchanged (no new field). Wire exposure deferred
  to M5/R5. Stage 1/2 LSP classifiers unchanged.
- `--check --json` stays lint-channel only: `f3_array` and `p3_double_rel`
  remain JSON `rc=0, []`; `p1_condmove`/`p4_field`/`loop` JSON code changes
  only through the existing Stage 3 ownership path.
- No new diagnostic number in `src/diagnostic.rs`; `E30003` is reused from
  `OWN_USE_AFTER_MOVE`.
- No P4 closure, no S5, no P5; `CAUTION — OWNERSHIP/SECURITY NOT
  PRODUCTION-READY` remains in force.
