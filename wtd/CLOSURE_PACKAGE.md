# G4 Cycle Closure Package — Commit Boundary (Release/Checkpoint Audit)

Date: 2026-09-05 · Worktree: `e17_clean` · Base HEAD: `14cf26e (feat(gap1): P1 …)`.
Purpose: fix the FINAL commit boundary for the G4 cycle. NO commit executed from this document —
execution waits for the literal `«نفّذ الـcommit»`.

## 0. STATUS — APPROVED (director, 2026-09-05)

- Commit 1 `feat(g4): G4-A + G4-B + B-VAR-01` — canonical + substitution base.
- Commit 2 `feat(g4-05): Chains A/B/C + tests/gap4_gates.rs` — whole gate suite rides Commit 2.
- Rule (binding): **B-VAR-01 and G4-05 never share a commit** (dependency direction
  G4-A/B → B-VAR-01 → G4-05 preserved).
- Docs/reports (`CLOSURE_PACKAGE.md` + plans + reports) stay OUT of source commits; a docs commit
  is OPTIONAL and separate, restricted to actual documentation.
- Excluded permanently (approved): KPI timestamp artifacts; the 10 untracked probe files;
  `probe_c_array_element_control`; any edit outside the two boundaries.
- At execution: implement ONLY the approved boundaries — no extra fix/clean/reorder.
- Measured-green reference = the COMPLETE combined state (lib 1705/0/7 · 16/16 gates · full suite
  2814/9); intermediate commits need not be individually green.

## 1. Current working-tree state

### 1.1 Tracked modifications (source surface)
| File | Δ | Hunk inventory |
|---|---|---|
| `src/arena_to_mir.rs` | +124/−7 | B-VAR-01: 2 hunks · G4-05: 5 hunks |
| `src/semantic_arena.rs` | +121/−1 | G4-A: 1 hunk · G4-B: 2 hunks · G4-05: 3 hunks |

Hunk→feature locator (verified by label comments):
- B-VAR-01 → a2m:324 (mir_type_id_of injection) + a2m:344 (fn `substitute_composite_typevar_for_instance`)
- G4-A → sema:4128 (visit_struct_impl canonical param restore)
- G4-B → sema:3214 (resolve_type_arg_string binding lookahead) + sema:3278 (unresolved_type_arg / Rule B)
- G4-05 Chain A → a2m:1066, 1111, 1198, 1529
- G4-05 Chain B → a2m:3784 (call-site receiver_map under active mapping)
- G4-05 Chain C → sema:5308, 5365, 5462 (node identity record + re-apply after the Unknown fallback)

### 1.2 Tracked modifications (admin artifacts — NOT source)
`compiler_kpi_week1.json` + `compiler_kpi_week1.md` — TIMESTAMP-only churn from an auto-generated
KPI report (diff = a single `"timestamp"` line each). NOT part of any feature.

### 1.3 Untracked (20 files)
- `tests/gap4_gates.rs` — the sanctioned 16-gate suite (G0, g4_01..g4_07, g4_n01..n03,
  b_var_01_d/e/f). **THE regression artifacts.**
- 10 probe files (`gap4_probe`, `c3_probe_{discriminant,ifs_vs_assigns,phase_timer}`,
  `dx2_probe_tmp`, `e031_ice_probe`, `e17_{p,q}_probe`, `i4_{adversarial_matrix,pathb_probe}`,
  `mh_probe`) — investigation evidence, NOT commit surface.
- 7 docs (`PLAN_GAP4_TREATMENT`, `PLAN_G4_05_TREATMENT`, `REPORT_GAP4_INVESTIGATION`,
  `REPORT_SLOTB_VARIANCE`, `REPORT_G4_05_GENERIC_CALL_RETURN`, `REPORT_G4_05_CLOSURE`,
  `REPORT_PARSER_ARRAY_FINDINGS`, `REPORT_C3_BARRIER_ANCHOR`) — evidence/decision records.
- Note: `tests/c3_probe_blockcount.rs` was DELETED this cycle (stale, E0425). It was untracked →
  no diff entry; the removal is documented in `REPORT_C3_BARRIER_ANCHOR.md`.

## 2. Boundary analysis (facts)

- B-VAR-01 and G4-05 rewrite the SAME two src files but in DISJOINT hunks → a clean hunk-level
  split between two commits is possible.
- semantic_arena's prior G4-A/G4-B edits are UNCOMMITTED (present against HEAD `14cf26e`) — they
  are the canonical-identity base that B-VAR-01's substitution gate and G4-05's node typing both
  build on. They must be deliberately placed, never stranded.
- `tests/gap4_gates.rs` is a single untracked file mixing gates for ALL four features — atomic:
  it can only be added whole in ONE commit.
- Measured-green unit: the COMBINED tree only (cargo test runs the WORKING TREE, not the index).
  Intermediate commits are NOT independently green by construction. The verified anchor = current
  combined state: lib 1705/0/7 · 16/16 gates · full suite 2814 pass / 9 ignored (sole red = the
  intentional untracked probe_c artifact).

## 3. Proposed commit boundary (2 source commits + optional docs)

### Commit 1 — G4 foundation (G4-A + G4-B + B-VAR-01)
`feat(g4): canonical identity + substitution base (G4-A, G4-B, B-VAR-01)`
- `src/semantic_arena.rs` — hunks sema:3214, sema:3278, sema:4128 (G4-A + G4-B)
- `src/arena_to_mir.rs` — hunks a2m:324, a2m:344 (B-VAR-01)
Rationale: the E0.3.1 groundwork. B-VAR-01's pre-check panic explicitly requires the arena's
canonical TypeVar ids (G4-A) to match the mapping keys — they were designed as one layer.

### Commit 2 — G4-05 treatment (Chains A + B + C) + the gate suite
`feat(g4-05): relative-return generic call node identity (chains A/B/C)`
- `src/arena_to_mir.rs` — Chain A hunks a2m:1066, 1111, 1198, 1529 + Chain B hunk a2m:3784
- `src/semantic_arena.rs` — Chain C hunks sema:5308, 5365, 5462
- `tests/gap4_gates.rs` — WHOLE new file (the 16-gate regression suite)
Rationale: gates ride the final feature commit → the committed tree is green at the LAST commit;
B-VAR-01 and G4-05 never share a commit (director rule).

### Commit 3 — OPTIONAL docs/evidence
`docs(g4-cycle): closure package, plans, reports`
- `PLAN_GAP4_TREATMENT.md`, `PLAN_G4_05_TREATMENT.md`, `REPORT_GAP4_INVESTIGATION.md`,
  `REPORT_SLOTB_VARIANCE.md`, `REPORT_G4_05_GENERIC_CALL_RETURN.md`, `REPORT_G4_05_CLOSURE.md`,
  `REPORT_PARSER_ARRAY_FINDINGS.md`, `REPORT_C3_BARRIER_ANCHOR.md`

### EXCLUDED permanently
- `compiler_kpi_week1.json` / `.md` — admin KPI churn (DO NOT commit). Recommended: `git restore`
  them at execution (timestamp-only), or leave working-tree-local per director choice.
- All 10 probe files — untracked evidence, stay OUT.

## 4. Decisions requested from the director
1. Boundary as proposed (Commits 1+2 split, gates in Commit 2)?
2. Docs commit (Commit 3) — DO or SKIP (leave docs untracked evidence)?
3. KPI artifacts — `git restore` (clean tree) or leave modified in the worktree?

## 5. Verification to re-run at execution time
Full `cargo test` anchor (lib 1705/0/7; gates 16/16; suite 2814/9 with the single documented
probe artifact) AFTER Commit 1 and AFTER Commit 2, to confirm the combined tree stays identical.
Commit messages follow repo style (feat/fix prefixes from `git log`).