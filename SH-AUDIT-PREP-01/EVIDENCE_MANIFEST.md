# EVIDENCE_MANIFEST.md — exact evidence locations

Every path is **repository-relative to `A:\wtd`** (so `wtd/src/main.rs` is
`A:\wtd\wtd\src\main.rs`). Every listed source/test/doc/fixture and every
`evidence/*` log is also present under `bundle/` at the same relative path, so the
auditor can work entirely from the bundle. Sizes and SHA-256 are in
`BUNDLE_MANIFEST.txt`.

Column meaning:

- **Authority** — whether the site can terminate compilation (`FATAL`), only
  prints (`ADVISORY`), is a producer of facts with no verdict power
  (`PRODUCER`), is a test (`TEST`), or is documentation (`DOC`).
- **Contract** — the section of `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` that binds
  the site (if any).
- **Tests** — tests that exercise it.
- **Run** — how to observe the evidence.
- **Limitations** — what the evidence does *not* prove.

All line numbers are as of HEAD `7d0ac19…`. Historical docs that cite other
lines are collected in §12.

---

## 1. Authority map (the one-paragraph version)

- The **shipping driver** is `wtd/src/main.rs`.
- The **only hard compile-time halts** on the default (non-arena) path are the
  diagnostic gates at `wtd/src/main.rs:2001-2013` and `:2117-2133`.
- The **arena path** (`--arena`) additionally halts on `mir_validator`
  (`main.rs:1539-1545`).
- The **Ownership Gate** (`wtd/src/ownership_gate.rs`) is **not invoked** by the
  driver at all.

---

## 2. Production driver & paths

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| A-01 | Driver entry / arg parse | `wtd/src/main.rs` | `main`, `raw_args` | 780-890 | FATAL (owns all exits) | §4.6 | e2e harnesses | `shahin <file>` | 1142-line driver; many legacy branches; not all exercised by tests |
| A-02 | Arena opt-in | `wtd/src/main.rs` | `use_arena` | 783, 1281 | n/a | — | — | `shahin --arena <file>` | default is non-arena |
| A-03 | Semantic error halt | `wtd/src/main.rs` | `has_errors`, `exit(1)` | 2001-2013 | FATAL | §4.6 | many | default path | halts on any session diagnostic error |
| A-04 | MIR/NLL error halt | `wtd/src/main.rs` | `has_errors`, `use_force` | 2117-2133 | FATAL unless `--force` | §4.7 | `ownership_*` suites | default path | `--force` suppresses halt |
| A-05 | Arena: OwnershipPass print | `wtd/src/main.rs` | `OwnershipPass::run`, `ownership.valid()` | 1373-1419 | ADVISORY (print only) | §4.5 (oracle) | — | `shahin --arena <file>` | never fatal |
| A-06 | Arena: mir_validator halt | `wtd/src/main.rs` | `validate_all_mir`, `has_validation_errors` | 1501, 1539-1545 | FATAL unless `--force` | — | `e033_mir_validator_pipeline` | `shahin --arena` | structural MIR only |
| A-07 | Default: mir-validate warnings | `wtd/src/main.rs` | `run_pass("mir-validate")` | 2193-2199, 2255-2261 | ADVISORY | — | — | default path | comment: post-canonicalize false positives |
| A-08 | Multi-level verifier | `wtd/src/main.rs` | `verify_level`, `validate_all_at_levels` | 797-805, 2303-2327 | FATAL only if `--verify` | — | — | `shahin --verify n <file>` | **off by default** |
| A-09 | `--force` | `wtd/src/main.rs` | `use_force` | 785 | override | §4.7 | — | `shahin --force` | demotes halt consequences |
| A-10 | Pass registration | `wtd/src/pass_manager/manager.rs` | `register_default_pipelines`, `register_pass` | 37, 223-231 | pipeline | — | — | default path | **does not register the gate** |
| A-11 | Gate channel (dead) | `wtd/src/pass_manager/context.rs` | `ownership_gate_report: Option<GateReport>` | 3, 34-36, 53 | ADVISORY / unused | §4.11 | — | — | field written only by gate; never read by driver |

## 3. Ownership Gate module (untracked, unwired)

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| G-01 | Gate pass | `wtd/src/ownership_gate.rs` | `OwnershipForward`, `impl Pass` | 546, 3279-3292 | ADVISORY (unwired) | §4.1 | 88 `#[test]` fns | `cargo test --lib -- ownership_gate` | 30 pass / 58 fail |
| G-02 | Verdict compute | `wtd/src/ownership_gate.rs` | `evaluate`, `overall_verdict` | 2971, 966 | ADVISORY | §4.4 | gate battery | same | precedence `Failed > Unavailable > Accept` |
| G-03 | Pipeline action | `wtd/src/ownership_gate.rs` | `pipeline_decision` | 1001 | ADVISORY | §4.6 | `pipeline_decision_force_preserves_original_verdict` | same | maps Reject→Halt(1), Unavailable→Halt(2) |
| G-04 | Module declaration | `wtd/src/lib.rs` | `pub mod ownership_gate;` | 161 | compile-only | — | — | `cargo build` | declaration only; does not wire it |
| G-05 | Move-transfer tag | `wtd/src/semantic_arena.rs` | `crate::ownership_gate::MoveTransferClass` | 382, 3483, 3773, 3815-3854 | PRODUCER tag | §4.9 | — | — | only gate symbol referenced by a production producer |
| G-06 | E2E gate suite | `wtd/tests/ownership_gate_e2e_halt.rs` | 4 tests, asserts `ACCEPT`/`HARD REJECT`/`NO VERDICT` | 50-116 | TEST | §4.4/§4.6 | itself | `cargo test --test ownership_gate_e2e_halt` | 1 pass / 3 fail; harness relies on strings the binary never prints |

## 4. Default-path enforcement chain

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| D-01 | Semantic ownership | `wtd/src/semantic/mod.rs` | `OwnershipSystem`, bulk `unsafe` | 5276, 5742; 45 `unsafe` sites | FATAL via A-03 | §4.8 | `ownership_*` suites | default path | engine is advisory relative to gate contract |
| D-02 | Lowering checks | `wtd/src/ast_to_mir.rs` | `nll::insert_automatic_drops`, `drop_elaboration::elaborate_drops`, `nll::validate_nll`, `region_inference::validate_region_constraints`, `borrow_check::borrow_check` | 584, 587, 596, 602, 608, 619, 624, 629, 635 | PRODUCER of diagnostics | §4.8 | `ownership_*` | default path only | **not called from `arena_to_mir.rs`** |
| D-03 | NLL engine | `wtd/src/nll.rs` | `validate_nll`, `insert_automatic_drops` | module-wide | PRODUCER | §4.8 INV-NLL-01 | `ownership_*` | — | legacy dataflow, not CFG-authoritative |
| D-04 | Borrow check | `wtd/src/borrow_check.rs` | `borrow_check` | 2449 (per contract doc); module-wide | PRODUCER | §4.8 INV-BORROW | `ownership_borrow` | — | emitted `[errorE40001]` on the "clean" fixture |
| D-05 | Polonius | `wtd/src/polonius.rs` | `detect_use_after_drop` | 1111 (per roadmap) | PRODUCER | §4.8 | `ownership_*` | — | labeled legacy/oracle |
| D-06 | Region inference | `wtd/src/region_inference.rs` | `validate_region_constraints` | module-wide | PRODUCER | §4.8 | `ownership_*` | — | — |
| D-07 | Drop elaboration | `wtd/src/drop_elaboration.rs` | `elaborate_drops` | module-wide | PRODUCER | §4.8 INV-DROP-01 | `ownership_*` | — | no verifier owns its output |
| D-08 | Oracle pass | `wtd/src/ownership_pass.rs` | `OwnershipPass`, move table | 36, 143, 277-279, 363-369 | ADVISORY (oracle) | §4.5 | `sh_soundness_audit` | — | explicitly oracle in roadmap |

## 5. Provenance producers (wired chain)

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| P-01 | Borrow fact record | `wtd/src/semantic_arena.rs` | `record_borrow_fact` | 3451 | PRODUCER | §4.9 | gate battery | — | uncommitted |
| P-02 | Borrow fact accessor | `wtd/src/semantic_arena.rs` | `borrow_fact_for_node` | 3473 | PRODUCER | §4.9 | gate battery | — | uncommitted |
| P-03 | Move fact record | `wtd/src/semantic_arena.rs` | `maybe_record_move_fact` | 3770 | PRODUCER | §4.9 | gate battery | — | tags use `MoveTransferClass` |
| P-04 | Fact on borrow | `wtd/src/mir.rs` | `BorrowData.fact` | 283-297 | DATA | §4.9 | gate battery | — | `Option<FactId>` |
| P-05 | Fact on move | `wtd/src/mir.rs` | `MirMoveRecord.fact` | 310-326 | DATA | §4.9 | gate battery | — | — |
| P-06 | Fact on drop | `wtd/src/mir.rs` | `MirDropRecord.fact` | 342-357 | DATA | §4.9 | gate battery | — | — |
| P-07 | Materialization | `wtd/src/arena_to_mir.rs` | borrow/materialize sites | per contract `:2675-2685` (stale) | PRODUCER | §4.9 | gate battery | — | verify current lines |

## 6. MIR validation / verification

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| V-01 | MIR validator | `wtd/src/mir_validator.rs` | `validate_all_mir` | 1-... | FATAL on arena path / ADVISORY default | — | `e033_mir_validator_pipeline` | `shahin --arena` | no cast validation |
| V-02 | MIR type check | `wtd/src/mir_type_check.rs` | mismatch discard | 83-85 | ADVISORY | — | — | — | **drops mismatches** |
| V-03 | MIR verifier | `wtd/src/verifier.rs` | `validate_all_at_levels`, `all_levels_valid` | 1-... | ADVISORY unless `--verify` | — | — | `shahin --verify n` | off by default |
| V-04 | MIR→IR | `wtd/src/mir_to_ir.rs` | `panic!`, `sdiv`/`srem`, ABI print | 1609, 2212, 2227, 455-475, 7392-7394 | FATAL (panic/ICE) | §4.6 codegen | — | full codegen | panics on missing return type; no div-by-zero IR guard |
| V-05 | Canonicalize | `wtd/src/mir_canonicalize.rs` | pass | module-west | pipeline | — | — | default path | false positives attested in A-07 |
| V-06 | CFG | `wtd/src/mir_cfg.rs` | producer | module | PRODUCER | §4.2 input 5 | — | — | gate does not consume it |

## 7. Security surfaces (trust boundaries)

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| S-01 | Raw-pointer pool aliasing | `wtd/src/arena_to_mir.rs` | `pool_str_intern` → `unsafe { &mut *(self.pool as *mut InternPool) }` | 862 | UB risk | — | none dedicated | static read | aliasing vs shared borrows |
| S-02 | No parser recursion cap | `wtd/src/parser.rs` | `ProgressGuard`, `MAX_PARSER_ITERATIONS` | 69-136 | exhaustion risk | — | none | deep-nesting input | only progress + 10k iteration cap |
| S-03 | Semantic recursion cap | `wtd/src/semantic/mod.rs` | `RecursionGuard::new(200)` | 1185 | mitigation | — | — | — | asymmetric vs parser |
| S-04 | Backend panics | `wtd/src/mir_to_ir.rs` | `panic!` missing return type | 2212, 2227 | ICE | — | none | crafted IR | unreachable from valid source? verify |
| S-05 | Field offset default | `wtd/src/mir_to_ir.rs` | offset 0 default | ~1609 | wrong-code risk | — | none | struct layout | verify |
| S-06 | Non-enforcing ABI check | `wtd/src/mir_to_ir.rs` | print-only verify | 455-475 | ADVISORY | — | — | — | — |
| S-07 | Mismatch discard | `wtd/src/mir_type_check.rs` | discard | 83-85 | soundness gap | — | — | — | — |
| S-08 | External runtime | `wtd/src/qamar/runtime.c` | C runtime, 45 KB | module | out of Rust model | — | — | `qamar` | scope decision needed |

## 8. Specification & freeze claims

| ID | Area | Path | Symbols | Lines | Authority | Contract | Tests | Run | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| C-01 | Ownership invariants | `wtd/spec/04_ownership.md` | INV-MEM-01..10, INV-MOVE-01/02, INV-BORROW-01..06, INV-NLL-01, INV-DROP-01, INV-CLOSURE-01 | 24-33, 155-195, 246, 271, 292, 331-351 | DOC (normative) | §4.8 | mapped in `sh_soundness_audit` | — | claims enforcement, often unbacked |
| C-02 | "Enforced" table | `wtd/spec/04_ownership_freeze.md` | "✅ Enforced" rows | 87-91 | DOC (claim) | — | — | — | freeze claims use-after-free/data-race/double-free/null "Enforced"; code disagrees |

## 9. Decision documents (claims vs. code)

| ID | Area | Path | Lines | Authority | Contract | What it claims | Reality check |
|---|---|---|---|---|---|---|---|
| N-01 | Contract freeze | `wtd/docs/compiler/decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` | whole; §4.1 cites `main.rs:830,845,853-855` | DOC | itself | gate registered + run first; Reject fatal | **stale/untrue of current tree** (gate unwired) |
| N-02 | Implementation contract | `wtd/docs/compiler/decisions/OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md` | whole; §1.2 cites `ownership_gate.rs:311,230` | DOC (DRAFT) | N-01 | tri-state channel to be wired at `main.rs:845-859` | channel field exists, driver never reads it |
| N-03 | Detector roadmap | `wtd/docs/compiler/decisions/OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md` | §1 table | DOC | N-01 | 6/7 obligations **Unavailable**; provenance is the only authority-grade detector | matches the unwired reality; **most honest doc** |
| N-04 | NLL evidence plan | `wtd/docs/compiler/decisions/OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_EVIDENCE_PLAN_R0.md` | whole | DOC | N-01 | NLL detector contract | referenced by `detector_nll.rs` |
| N-05 | Batch evidence reports | `wtd/docs/compiler/decisions/OWNERSHIP_GATE_BATCH1_*`, `_BATCH2_3_*`, `_CLOSED_VERIFIED_*` | whole | DOC (historical) | — | claim closures/green suites | **not reproduced** by current battery |

## 10. Tests

| ID | Area | Path | Tests | Lines | Authority | Run | Baseline | Limitations |
|---|---|---|---|---|---|---|---|---|
| T-01 | Gate E2E | `wtd/tests/ownership_gate_e2e_halt.rs` | 4 | 50-116 | TEST | `cargo test --test ownership_gate_e2e_halt` | 1 pass / 3 fail | asserts unreachable strings |
| T-02 | Soundness audit | `wtd/tests/sh_soundness_audit.rs` | 3 | 221-246, 253-304, 314-385 | TEST | `cargo test --test sh_soundness_audit` | 3 pass | `sh_audit_1_triage` assertion is `finding_count == 0 \|\| true` (`:243`) — cannot fail |
| T-03 | Ownership R3b | `wtd/tests/ownership_r3b.rs` | 18 | 443; panic at 488 | TEST | `cargo test --test ownership_r3b` | 17 pass / 1 fail | pre-existing failure |
| T-04 | E4 control flow | `wtd/tests/sh_audit_e4_control_flow.rs` | 2 | 657; panic at 704 | TEST | `cargo test --test sh_audit_e4_control_flow` | 1 pass / 1 fail | pre-existing failure |
| T-05 | Ownership suite family | `wtd/tests/ownership_{tests,move,borrow,edge_cases,memory_safety,type_safety,concurrency,stress_tests,r3b6,r4_gates,r8_gates}.rs`, `wtd/tests/partial_move.rs`, `wtd/tests/test_ownership_regression.rs` | many | — | TEST | see `BASELINE.md` | green (except T-03) | green ≠ sound; own-engine tests |
| T-06 | Gate unit battery | `wtd/src/ownership_gate.rs` | 88 | 3338-... | TEST | `cargo test --lib -- ownership_gate` | 30 pass / 58 fail | in the unwired module |
| T-07 | Foundation audit | `wtd/tests/foundation_audit.rs` | 41 | — | TEST | `cargo test --test foundation_audit` | 41 pass | not ownership-specific |
| T-08 | MIR validator pipeline | `wtd/tests/e033_mir_validator_pipeline.rs` (name per manifest) | 9 | — | TEST | `cargo test --test e033_mir_validator_pipeline` | 9 pass | — |

## 11. Fixtures

| ID | Path | Purpose | Baseline behavior |
|---|---|---|---|
| F-01 | `wtd/tests/b23_probe_field_borrow.sha` | gate "must HARD REJECT" fixture (field borrow) | legacy path **accepts**, reaches backend marker `4c️⃣` |
| F-02 | `wtd/tests/b23_probe_borrow.sha` | gate "clean Accept" fixture (whole-place borrow) | legacy path **rejects**: `[errorE40001] مرجع معلق` |
| F-03 | `wtd/tests/simple_test.sha` | gate "Accept" fixture | no gate verdict printed |
| F-04 | `wtd/tests/b23_probe_move.sha`, `b23_probe_ambig.sha`, `b23_probe_param_borrow.sha`, `b23_probe_str.sha` | gate probe family | not asserted by E2E |

## 12. Known stale citations in historical docs

The auditor should not trust these without re-checking:

| Claim in doc | Doc | Current truth |
|---|---|---|
| Gate registered/run at `main.rs:830,845`; fatal `:853-855` | N-01 §4.1/§4.6 | `main.rs` has **no** gate call sites |
| `semantic_arena.rs:3014` fact record | N-01 §4.9 | `record_borrow_fact` is at `semantic_arena.rs:3451` |
| `semantic_arena.rs:3036` fact accessor | N-01 §4.9 | `borrow_fact_for_node` is at `semantic_arena.rs:3473` |
| `arena_to_mir.rs:2675-2685` fact field | N-01 §4.9 | verify current line |
| `semantic_arena.rs:270,3022-3023` table | N-03 §1 | verify current line |
| `arena_to_mir.rs:2676` materialize | N-03 §1 | verify current line |
| `main.rs:1035` backend marker | `ownership_gate_e2e_halt.rs:11` | marker is at `main.rs:1823` (arena) / `:2341` (default) |
| "release build" backend marker absent | `ownership_gate_e2e_halt.rs` | environment-dependent; see `BASELINE.md` §3.3 |

---

## 13. Fast reproduction recipes

```powershell
# (env block from BASELINE.md §2 first)
cd A:\wtd\wtd

# 1. Confirm the gate is unwired:
Select-String -Path src\main.rs -Pattern "ownership_gate|OwnershipForward|GateVerdict|pipeline_decision|GateReport"
#   expected: no output

# 2. Confirm the pass pipeline omits the gate:
Select-String -Path src\pass_manager\manager.rs -Pattern "register_pass"
#   expected: 8 registrations, none the gate

# 3. Baseline failures:
cargo test -j1 --lib -- ownership_gate
cargo test -j1 --test ownership_gate_e2e_halt

# 4. Observe shipping behavior on a gate fixture:
cargo run -j1 --quiet -- tests\b23_probe_field_borrow.sha
cargo run -j1 --quiet -- tests\b23_probe_borrow.sha
```
