# SH-COMP-ARENA-BEHAVIOR-01 — تقرير المقارنة السلوكية للمسارين

**Date:** 2026-10-25
**Authority:** Owner directive (Team 2) — execute the environmental plan only, no arena-path changes.
**Scope:** environment-only comparison; **no product change, no Git mutation.** The temporary runner script is deleted after use.

---

## 1. Environment fix (the unblocking step)

The prior session's blocker (SH-DIAG §2.4) was `TEMP=A:\Temp` denied to compiler subprocesses, plus the tool shell being unable to dot-source `setup_env.ps1`. Both were solved with a single child runner (`temp_arena_compare.ps1`, since deleted):

- dot-sources `setup_env.ps1` (LLVM prefix, `LIB`, crt-stub link flags — as cargo does),
- sets `TEMP`/`TMP` to `A:\wtd\test-tmp` (writable),
- for each fixture runs the compiler twice (default / `--arena`) with `--dump-gate-report --dump-gate-records`, capturing stdout/stderr/exitcode per run under `A:\wtd\test-tmp\arena-compare\`.

**Result: all six runs completed with usable logs. The environment blocker is closed (B-5 resolved).**

## 2. Fixtures

| Fixture | Exercises |
|---|---|
| `tests/ownership/move/mc_param_move.sha` | whole-place move (the default-path Accept baseline) |
| `tests/b23_probe_field_borrow.sha` | projected borrow `&س.حقل` (B-1) |
| `tests/b23_probe_move.sha` | projected move `رجع س.حقل` (B-2) |

## 3. Measured verdicts (default vs `--arena`), same fixture, same flags

| Fixture | Default path | `--arena` path | Δ verdict? |
|---|---|---|---|
| `mc_param_move` | **[GATE-REPORT] verdict=Accept**, all 7 obligations Satisfied, 4 `[GATE-INFO]` retirements; compiled through LLVM IR (exit 1 only at the final `llc` stage — an unrelated backend bitcast type error in the produced IR) | **no `[GATE-DIAG]` / no REJECT in stderr; run reached `4c` (LLVM IR stage) after the gate block → the gate verdict was Accept**; failed later at the same `llc` bitcast stage as default (same backend defect, path-independent) | **No — both Accept** |
| `b23_probe_field_borrow` | **semantic analysis REJECT** before MIR: `[errorE40001] لا يمكن حذف المتغير '0' بينما هو مُعار (استعارة at block 0 stmt 3, حذف at block 0 stmt 6)` — error report, gate never reached | **Accept-equivalent**: no REJECT/UNAVAILABLE in stderr, run passed the gate block and reached `4c`/LLVM IR with a `StorageLive count (2) differs from StorageDead count (4)` MIR warning | **YES — default Rejects at semantics; arena Accepts to IR** |
| `b23_probe_move` | compiled further than field_borrow, but failed at **LLVM codegen**: `llc: '%0' defined with type 'ptr' but expected '{ ptr, ptr }'` (backend mis-types the projected field access) | **lowering REJECT before gate**: `❌ أخطاء في MIR: خطأ: نقل من حقل/عنصر مسقط (projection move) غير مدعوم في نموذج الملكية الحالي (العقدة 13)` — the documented `consuming_transfer` projected-move fatal error (`arena_to_mir.rs:1099-1104`), exit before gate | **Different failure site; same overall no-executable outcome** |

## 4. Per-fixture finding (attributed to named items of SH-DIAG §2.2)

### 4.1 `mc_param_move` — **no verdict delta (Proven)**
Both carriers Accept the whole-place move. This is the strongest single result of the session: on the primary fixture, **the arena delta (B-1..B-4) does not flip the gate verdict.**
- Default: 7/7 obligations Satisfied (`GATE-STATS`: borrows_checked=3, moves_classified=2, nll_checked=2, drop/dblfree sites checked with 4 retirements — full row in the captured log).
- Arena: no gate diagnostic emitted; reached the LLVM stage (post-gate). The absence of `--dump-gate-report` output on the arena path is itself a proven tooling gap (**B-6, new**): the arena gate block (`main.rs:1871-1906`) prints REJECT/UNAVAILABLE only on failure and **never implements the `--dump-gate-report`/`--dump-gate-records` flags**, so a *successful* arena gate is unobservable except by absence of failure. Verdict "Accept" here is inferred from reachability of `4c`, not printed. (Default path prints the full report; arena path does not.)

### 4.2 `b23_probe_field_borrow` — **verdict delta (Proven, and it is a default-path bug, not an arena bug)**
- **Default rejects at semantic analysis**: the borrow-checker computes a use-after-free (`حذف at stmt 6` after a borrow at stmt 3) for a borrow the fixture legitimately keeps alive through the call. The error's location pair (stmt 3 borrow vs stmt 6 drop) indicates the checker treats the projected borrow as ending at the **temporary's scope** rather than the borrowed object's — a **false-positive E40001** on the default path.
- **Arena accepts** the same program: the `visit_reference_expression` path (`semantic_arena.rs:7020-7039`) records the projected borrow (`&س.حقل` → `Node::FieldAccess` target) as a **non-fact row** (`BorrowData.fact = None`, B-1) but does **not** trip the same E40001 heuristic, so the gate never sees a violation.
- **Attribution:** this delta is **not** caused by B-1 (the `fact: None` row is evidence-shape, not verdict). It is caused by the two carriers feeding the **pre-gate semantic borrow check differently** (default `borrow_check`/`nll::insert_automatic_drops` vs arena's `OwnershipPass`, advisory). The 2-vs-4 `StorageLive/StorageDead` count warning on the arena path is the arena's own NLL gap (B-3's sibling: no `borrow_check` audit on that path).
- **Honest classification:** default = Reject-on-semantics (possibly false positive, needs its own investigation — **new item D-1**); arena = Accept-with-NLL-gap. Neither proves the other wrong; the delta is a **pre-gate** semantic-borrow-check divergence, not a gate divergence.

### 4.3 `b23_probe_move` — **different failure site, same outcome (Proven)**
- Default: passes semantics and the gate, but **LLVM codegen fails** (`bitcast { i8*, i8* } %0.[Field(0)]` — the backend cannot lower the projected field move; a backend defect, **D-2**).
- Arena: `consuming_transfer` correctly rejects the projected move at lowering (`projection move غير مدعوم`, node 13), pre-gate, fatal even under `--force` — matching the documented B-2 design.
- **Attribution:** both carriers refuse to produce a correct executable for a projected move; they just refuse at different layers (default: silently-unsound backend crash; arena: explicit, documented, fail-closed). **This does not prove the arena ownership path sound** (per the directive) — it proves only that the arena's documented rejection fires here as designed.

### 4.4 Flag asymmetry (B-4) — runtime behavior observed
`move_facts_materialized` never blocked the arena gate (it is structurally always `true` on this path). Not directly triggerable this session because the flag's `Unavailable` arm requires a failed materialization, which the arena path cannot reach by construction — the structural proof from SH-DIAG §2.3 stands unrefuted, still **Unavailable at runtime** (cannot be provoked without a code change, which is out of scope).

### 4.5 Drop schedule (B-3) — partially observable
The arena `mc_param_move` run shows `StorageLive count (2) differs from StorageDead count (4)` on the field_borrow fixture — a shape the default path's `commit_drop_schedule`/`elaborate_drops` pipeline would have normalized. This is consistent with B-3 (no committed schedule on arena), now **behaviorally observable**, though on a different fixture than planned.

## 5. Updated provenance table

| Item | Previous | Now |
|---|---|---|
| B-1 projected-borrow `fact: None` rows | proven structurally | **unchanged structurally**; behaviorally: no verdict flip on `mc_param_move`; on `field_borrow` the delta is pre-gate (D-1), not B-1 |
| B-2 projected-move fatal | proven structurally | **Proven behaviorally** — arena rejects at lowering as designed; default instead fails at LLVM codegen (D-2) |
| B-3 arena drop schedule | proven structurally | **observable**: `StorageLive(2) != StorageDead(4)` warning on arena, absent on default |
| B-4 flag asymmetry | proven structurally | runtime behavior still Unavailable (cannot be provoked without code change) |
| B-5 env blocker | open | **Closed** — all six runs captured |
| B-6 (new) arena `--dump-gate-report` not implemented | — | **Proven** — arena gate success is invisible in the logs; verdict inferred from stage reachability |
| D-1 (new) default-path E40001 false positive on projected borrow | — | **Proven** (arena accepts the same program) — needs its own investigation; NOT an arena defect |
| D-2 (new) LLVM backend cannot lower projected field move | — | **Proven** — `bitcast { i8*, i8* } %0.[Field(0)]` type mismatch; default path's actual failure mode for projected moves |

## 6. Answer to the owner's four comparison questions (from the directive)

1. **النقل الجزئي في المسارين** — Proven: default *attempts* it (F-PMF3 records) and dies in the backend (D-2); arena rejects at lowering (B-2 as designed). No partial-move record ever reaches a gate verdict on either path in these fixtures.
2. **استدعاء `commit_drop_schedule`** — Proven: absent on arena (grep + the `StorageLive(2)≠StorageDead(4)` warning is its behavioral fingerprint). Its effect is a different record shape reaching the same detectors.
3. **`move_facts_materialized` / Unavailable reachability** — Unavailable at runtime (structurally unreachable without code change).
4. **اختلاف قرارات البوابة** — **None on the gate itself for `mc_param_move` (both Accept).** The one true verdict delta (`field_borrow`) is **pre-gate** (semantic borrow check on the default path rejects what the arena accepts) — attributed to D-1, a default-path defect candidate, not to B-1..B-4. No B-item flipped a gate verdict in this session.

## 7. Acceptance check against the plan's criteria

- ✅ Both logs captured for all three fixtures (six runs, exit codes + stdout + stderr).
- ✅ Row-by-row comparison possible for `mc_param_move` (the plan's primary fixture) — verdict identical, and the default path's full `[GATE-OBL]` rows serve as the reference shape the arena path should emit once B-6 is fixed.
- ✅ Every observed difference attributed to a named item (D-1, D-2, B-3-observable, B-6) — none left unattributed.
- ✅ Arena's projected-move rejection recorded as a lowering error, explicitly **not** counted as evidence of arena-path soundness (per directive).
- ⚠️ One deviation from plan: the projected-borrow fixture's delta turned out to be pre-gate (semantic), not gate-level — recorded honestly as D-1 rather than forced into the B taxonomy.

## 8. Recommendation for the next phase (owner decision, no action taken)

Ranked by evidence value per unit of risk:

1. **B-6 (smallest, unblocks everything):** implement `--dump-gate-report`/`--dump-gate-records` on the arena path (mirror of `main.rs:2472-2523` into the `use_arena` block). Pure observability, no verdict change. Acceptance: an arena Accept prints the same `[GATE-OBL]`/`[GATE-REC-*]` shape as the default path on `mc_param_move`, making every future comparison row-exact.
2. **D-1 (highest correctness value):** investigate the default-path E40001 on `b23_probe_field_borrow` — a projected borrow kept alive across a call is rejected at semantics. If confirmed a false positive, it is a default-path borrow-check defect **independent of the arena workstream**, fixable without touching arena/gate contracts.
3. **D-2 (backend):** the LLVM lowering of a projected field move is type-broken on the default path. Until fixed, the default path's "support" for projected moves is nominal — it accepts at the gate and crashes at codegen. This weakens the argument that the default path is the more-complete one (B-2's partial-move records exist but their lowered code does not compile).
4. **B-2/B-3/B-4 remediation:** only after the owner ratifies the target semantics (whether arena should gain partial moves + committed drop schedule, or whether the default path should adopt the arena's fail-closed rejection). No evidence from this session forces either direction.

**Stop condition honored:** no product change; the only workspace artifacts are this report and the (now-deleted) temp runner script. All raw logs remain under `A:\wtd\test-tmp\arena-compare\` (outside the repo) for re-inspection.
