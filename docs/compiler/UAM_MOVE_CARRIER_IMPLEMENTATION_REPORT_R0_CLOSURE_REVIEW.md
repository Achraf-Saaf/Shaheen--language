# UAM Closure Review — Team 1 (R0)

Date: 2026-09-21 — Reviewer: Team 1 — Subject: `docs/compiler/UAM_MOVE_CARRIER_IMPLEMENTATION_REPORT_R0.md`

Scope of review: verify every evidence claim in the report against the ACTUAL working
tree, and confirm the E17 attribution is documented and provably separated from UAM.
No expansion, no side fixes, no detector opened.

---

## 1. Method
All re-verification performed on the live working tree `A:\wtd\wtd` with
`target/debug/shahin.exe` (rebuilt) and `cargo test`. Fresh evidence was regenerated
for this review; no report claim was taken on trust.

## 2. Claim-by-claim verification

| # | Report claim | Verification | Result |
|---|---|---|---|
| C1 | Legal String move emits `Assign(1, use(move(0)))` in MIR | `clean_string.sha` fresh run: instructions `["StorageLive(0)","Assign(0, use(String(\"نص\")))","StorageLive(1)","Assign(1, use(move(0)))","Drop(1)","StorageDead(1)","Drop(0)","StorageDead(0)","..."]` | ✅ VERIFIED |
| C2 | OGA-UAM Satisfied: 1 Move end-point, 0 use-after-move, 0 false-Move, 0 false-Copy | fresh run: `OGA-UAM … authority-grade UAM: 1 emitted Move end-point(s) cross-checked; 0 use-after-move; 0 false-Move(s); 0 false-Copy(s)`; gate OGA-UAM ✅ | ✅ VERIFIED |
| C3 | Legal program keeps Production Unavailable → exit 2 | fresh run: `EXIT[clean]=2`; `EXIT[pristine]=2` (Number stays Copy, 0 emitted Moves) | ✅ VERIFIED |
| C4 | String reuse-after-move reaches hard rejection → exit 1 via MIR validator | field run: `MIR validation error in 'shahin_main': Local 0 used after move at b0:5`; `EXIT[violation]=1` | ✅ VERIFIED |
| C5 | `--force` does NOT bypass this hard halt | fresh run: `EXIT[violation--force]=1` (arena→MIR errors are fatal at `main.rs:754`, before the Gate) | ✅ VERIFIED |
| C6 | Test counters | fresh runs: lib `1708 passed, 0 failed, 7 ignored`; ownership_gate `27`; arena_to_mir `105`; semantic_arena `122` (5 ignored); mir `274` | ✅ VERIFIED |
| C7 | Tamper/Reject tests exist as named | `src/ownership_gate.rs`: `ac_uam_reuse_of_moved_string_rejects_with_oga_uam` (:1624), `ac_uam_unbacked_emitted_move_is_false_move_reject` (:1708), `ac_uam_unserved_golden_fact_is_false_copy_reject` (:1732), `ac_prod_carrier_records_align_exactly_with_emitted_moves` (:1794) — all inside the 27 green tests | ✅ VERIFIED |
| C8 | Probe/worktree cleanup, temporary files restored | probe tests removed; `head_check` worktree removed; e10/e19 WIP targets restored under `tests/` (still untracked, still non-compiling — flagged, untouched) | ✅ VERIFIED |
| C9 | No commit performed | `git status` unchanged: UAM files uncommitted (per lead order) | ✅ VERIFIED |

## 3. E17 attribution — mechanism-level verification (not just outcome)
The report attributes `differential_different_sources_produce_different_pipeline`
(same IR hash for `س + ص` and `س - ص`) to the pre-existing E17 inferred-template
rework, NOT to UAM. Verified in four independent ways:

1. **HEAD baseline passes**: detached worktree at `7d0ac19` → `mir.len=1`, IR hashes
   differ (`0200b2…` vs `555874…`) → test ok.
2. **UAM invariance**: with the UAM materializer hook (`semantic_arena.rs:1074`)
   temporarily disabled, the test STILL fails — the UAM code path cannot be the cause.
3. **Mechanism (direct)**: for `دالة جمع(س, ص) { ارجع س + ص }` the working tree yields
   `has_generic_function_legacy("جمع") = true` with `GenericParamInfo { name: "س",
   type_var: 0, …Type }` and `…{ name: "ص", … }` — i.e. the E17 P1 block
   (`semantic_arena.rs:3885-3908`) registered untyped value-params as an inferred
   template. Consequence: `arena_to_mir.rs:874-875` routes `جمع` to the template
   queue, `generate_mir` returns `mir.len=0`, and `generate_ir_from_mir` emits an
   identical empty module for BOTH operators → equal IR hashes.
4. **Disconnection**: the failing programs contain no Strings, no Moves, no facts; the
   carrier and gate never execute in that path.

Conclusion: the regression is real, documented, dated to earlier uncommitted E17
rework, and fully separated from UAM. It is out of scope and NOT treated as a UAM
defect. No side fix performed (per lead order).

## 4. Differences / notes (non-blocking)
- Report §2 phrasing "Gate UAM detector is the inner belt" is accurate and confirmed:
  for the fielded String-reuse shape the rejection surfaces at the MIR-validator stage
  (outer belt) BEFORE the Gate; the Gate-side Reject path is exercised by the AC-UAM
  unit tests listed in C7. Report language already frames this correctly.
- All frozen/authoritative contract docs remain unmodified.

## 5. Verdict
**REVIEW PASSED.** Every evidence claim matches the actual tree; test counts are
reproduced fresh; the E17 attribution is mechanism-proven and separated from UAM;
tree is clean of review artifacts.

Per lead decision chain: **OGA-UAM = CLOSED / VERIFIED** (declared upon this
passing review); module is FROZEN. No further work on UAM; no MOVE/BORROW/NLL/DROP/
DBLFREE opened; no scope expansion; no side fixes.

**STOP.**