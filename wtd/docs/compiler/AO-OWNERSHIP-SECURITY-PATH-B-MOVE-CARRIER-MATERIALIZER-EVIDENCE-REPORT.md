# AO-OWNERSHIP-SECURITY — Path B Canonical Move-Carrier Materialization Evidence Report

- **Date:** 2026-10-13
- **Increment:** Path B (`analyze_with_arena` → `generate_mir_from_program`, NO `Arena<Node>`)
  must legitimately **materialize** a `CanonicalMoveTable` from the analyzed AST so
  `OGA-UAM` / `OGA-MOVE` can reach `Satisfied` for valid programs instead of the
  Blocker-C always-`Unavailable` (exit 2).
- **Status:** IMPLEMENTED — unit-runtime VERIFIED. The move carrier materializes, the
  fact-gated flip fires, and the Gate accepts/rejects/fails-closed correctly. One
  **pre-existing, orthogonal** drop-schedule defect surfaced by the mandated positive
  program is **documented, not fixed** (see §7).
- **Files changed (uncommitted working tree):**
  - `src/semantic_arena.rs` — AST materializer + span-keyed fact lookup.
  - `src/ast_to_mir.rs` — fact-gated `Move` flip + move records; spurious `Move`→`Copy`;
    post-drop-elaboration `MirDropRecord` snapshot.
  - `src/ownership_gate.rs` — new Path B unit tests (5 added).
  - `src/main.rs` — call the materializer before lowering.
  - `src/mir.rs` — `add_move_record` helper (already present from prior increment).
- **Verification limit:** no LLVM-driven end-to-end run is possible in this environment
  (see §9). This report claims **only** what the unit runtime actually executed.

---

## 1. Objective

Close Blocker C on the *default* production path. Path B is the production MIR path
(`--arena` is opt-in and constructs an `Arena<Node>`; Path B does not). Before this
increment, `OwnershipInput.canonical_move` was `None` on Path B, so `OGA-MOVE` /
`OGA-UAM` resolved to `Unavailable` → overall `Unavailable` (exit 2) for **every**
program, including valid ones. The increment makes Path B materialize a **real** move
carrier from the analyzed AST — never an `Arena<Node>`, never a fabricated
`materialized` flag — so the Gate evaluates real evidence.

## 2. What was implemented

### 2.1 AST materializer (`semantic_arena.rs`)

`SemanticArena::materialize_move_facts_ast(&mut self, programs: &[&Program]) -> bool`
walks the analyzed AST with a mini scope resolver that mirrors the Arena hosts. It:

- recurses through block / function / `for` / `if` / `while` / `loop` / `print` /
  call / field / index / struct-literal forms;
- classifies every candidate transfer host through the same authority the Gate uses,
  `type_prop_map.classify` (`Copy` → skip; `Move`/`Unresolved` → record);
- records a `MoveFact` per host, anchored to a synthetic `NodeId` and given a span via
  `source_spans.alloc(Span::dummy())`.

**Verification is fail-closed.** After the walk, every recorded fact must be anchored
in `move_fact_ids` and classify non-`Copy`; otherwise `ok = false`.
`move_facts_materialized` is set to the result **only after** full collection and
verification. A `false` result leaves the carrier ABSENT, so the Gate resolves
`Unavailable` — never a partial or vacuous `Satisfied`.

Fact kinds recorded mirror the Arena classes: `Bind`, `Return`, `StructField`, etc.

### 2.2 Span-keyed lookup (`semantic_arena.rs`)

Because Path B's lowering has AST expression spans but no `NodeId`, the carrier is
also keyed by the **source expression's `SourceSpan`**:

- new fields `move_fact_by_span: HashMap<SourceSpan, FactId>` and `source_spans: SpanTable`;
- `pub fn move_fact_for_span(&self, &SourceSpan) -> Option<FactId>` — the Path B mirror
  of `move_fact_for_node`.

### 2.3 Fact-gated `Move` flip (`ast_to_mir.rs`)

`lower_consuming_expression` now takes `terminal: bool` and flips a read to
`Operand::Move` **only** when `move_fact_for_span(ident.span)` returns
`Some(fact)`. The previous `needs_drop` heuristic is retired: it flipped for
non-canonical hosts (e.g. call arguments), producing moves with no provenance. On
every flip the carrier pushes a `MirMoveRecord { place, ty, location, terminal,
fact: Some(fid) }` anchored to that fact. Call sites were updated (`lower_return`
passes `terminal = true`; ordinary value positions pass `false`).

Spurious `Move`-class `Operand::Move` for fresh single-use temporaries were demoted to
`Operand::Copy`. One known exception is **left unchanged deliberately** so it fails
closed: closure-capture `Move` at `ast_to_mir.rs:5277` (see §8).

### 2.4 `main.rs` wiring

`sema_arena.materialize_move_facts_ast(&all_programs[..]);` runs **after** the program
list is assembled and **before** `generate_mir_from_program`. The Gate evaluates the
real AST-derived table at `main.rs:2393–2410`, immediately **before**
`generate_ir_from_mir` (~2416), with **no un-re-evaluated MIR mutation in between**.
`--force` is not consulted in the gate block; it cannot bypass evaluation.

## 3. Drop-carrier correction found while validating (`ast_to_mir.rs`)

While verifying the mandated positive program it was found that Path B's drop
**schedule is rewritten after lowering** by `nll::insert_automatic_drops` and
`drop_elaboration::elaborate_drops`, so a `MirDropRecord` captured at lowering time
(inside `drop_all_active_locals`) desyncs from the shipping emission. The
lowering-time record push was reverted; instead `generate_mir` now snapshots
`MirDropRecord`s **after** those two passes, by scanning the final
`Instruction::Drop` sites. This is **carrier-only** (codegen unchanged) and makes the
`MirDropRecord`s describe what the shipping MIR actually executes — the same
"record what is emitted" contract `ArenaToMir` provides, taken at the only point at
which Path B's drop schedule is stable.

## 3bis. Why this matters for the move carrier

None of §2 changes codegen. The only runtime-visible changes are (a) `Operand::Move`
where a canonical fact exists (previously `Copy` by heuristic), and (b) the
`move_records` / `drop_records` provenance the Gate consumes. The change is strictly
narrower than the retired heuristic, which was the Blocker-C risk.

## 4. Test evidence

All new tests are **unit tests under `src/`** (`ownership_gate.rs::tests`); integration
crates cannot link in this environment. Driver `path_b_drive(source)` mirrors the
`main.rs` Path B sequence: parse → normalize → `analyze_with_arena` →
`materialize_move_facts_ast` → `generate_mir_from_program` → `main.rs`-style transport.

### 4.1 Path B focused suite

Command (shipping config, `optimize_mir` enabled):

```
cargo +stable-x86_64-pc-windows-msvc test --lib ownership_gate::tests::path_b
```

Result: **6 passed; 0 failed** (`PATHB_EXIT=0`).

| Test | Behavior proven | Result |
| --- | --- | --- |
| `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied` *(prior increment)* | No carrier ⇒ `Unavailable`, never `Satisfied` | PASS |
| `path_b_positive_no_transfer_program_accepts` | Valid numbers-only program ⇒ carrier materializes, 0 facts, `OGA-MOVE` Satisfied, `Accept` | PASS |
| `path_b_positive_represented_transfer_accepts` | Genuine represented transfer (`أرجع أ`, a `Return` fact) ⇒ fact-gated flip + record, `OGA-MOVE`/`OGA-UAM` Satisfied, all obligations Satisfied, `Accept` | PASS |
| `path_b_ast_materializes_real_struct_field_move_and_rejects_unrepresented_transfer` *(renamed; see UPDATE note below)* | Real `StructField` transfer the MIR does not represent ⇒ materialized, fact unserved ⇒ `OGA-MOVE` Failed ⇒ `Reject` (never vacuous Satisfied) | PASS |
| `path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect` | Mandated `ش2 = ش1` program: carrier materializes, `Bind` fact + record, `OGA-MOVE`/`OGA-UAM` Satisfied, but `OGA-DROP` Failed (orthogonal defect §7) ⇒ `Reject` | PASS |
| `path_b_move_carrier_fails_closed_never_accepts_fabrication` | 3 hand-built fabrication shapes (emitted Move w/o record; record on un-anchored fact; `fact: None` + empty materialized table) never Accept | PASS |

> UPDATE: the row above documents the behavior proven at that time. After option 3
> (`AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01`) the `StructField` host is executed by the
> shipping MIR, so that test was renamed to
> `path_b_ast_materializes_and_represents_real_struct_field_move` and its
> expectation inverted to `OGA-MOVE` Satisfied / `Accept`. See
> `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`.

The `fails_closed` test proves each fabrication fails closed:
(a) emitted `Move` with no record ⇒ Failed/`Reject`;
(b) record anchored to a `FactId` absent from `move_fact_ids` ⇒ Failed/`Reject`;
(c) `fact: None` record with an empty materialized table ⇒ `Unavailable`, never `Accept`.

### 4.2 Regression counts

| Filter | Before this increment | After this increment |
| --- | --- | --- |
| `ownership_gate::tests` | 77 passed / 25 failed (blinded-by-borrow-table) | **82 passed / 25 failed** (+5 new) |
| `ast_to_mir` | — | 2 passed / 0 failed |
| `drop_elaboration` | — | 17 passed / 0 failed |
| `semantic_arena` | — | 122 passed / 0 failed / 5 ignored |

The **failure set is unchanged**: the same 25 `ownership_gate` failures, all in the
BORROW / borrow-table analog that is explicitly out of scope for this increment
(§8). No new failures were introduced.

### 4.3 Compile gate

```
cargo +stable-x86_64-pc-windows-msvc check --bin shahin   → exit 0
```

(pre-existing warnings only; no new errors).

## 5. Gate ordering / `--force`

- Materializer runs before lowering (`main.rs:2117`), lowering at `main.rs:2119`.
- Gate builds `OwnershipInput` and evaluates at `main.rs:2393–2410`.
- `generate_ir_from_mir` runs at `main.rs:~2416` — after the gate, with no MIR
  mutation between evaluation and backend entry.
- `--force` appears only in the earlier MIR-verifier block (`main.rs:2365`) and never
  in the Gate block: it cannot bypass the ownership gate.

## 6. Invariants preserved

- REPRESENTED / JUSTIFIED_ABSENT / UNRESOLVED / CONTRADICTORY distinction is intact;
  `materialized` gates **only** `OGA-UAM` / `OGA-MOVE`.
- `OGA-PROV` / `OGA-BORROW` / `OGA-NLL` / `OGA-DROP` / `OGA-DBLFREE` always evaluate,
  so a positive program must satisfy all of them to `Accept`.
- No fabricated fact: the AST walk records only `Move`/`Unresolved` classes; the flip
  fires only on a real span-keyed fact; an unrepresented real transfer stays Failed.
- `overall_verdict` precedence unchanged: any `Failed` → `Reject`; else any
  `Unavailable` → `Unavailable`; else `Accept`.

## 7. Surfaced finding — pre-existing drop-schedule defect (NOT fixed here)

The mandated positive program
(`هيكل شخص { اسم: نص }` / `متغير ش1 = …` / `متغير ش2 = ش1`) reaches `OGA-MOVE` and
`OGA-UAM` `Satisfied` (the increment's deliverable), but the **overall verdict is
`Reject`**, driven by `OGA-DROP Failed` — **not** by the move carrier.

Root cause (established by direct MIR inspection, `SHAHIN_NO_MIR_OPT=1` and default):

1. `ast_to_mir::lower_block_statement` emits `StorageDead(ش2)` on the **body block** at
   the function-body scope exit;
2. the actual `Drop(ش2)` is emitted on the separate **cleanup block** created for the
   implicit return;
3. `drop_elaboration` marks a move path moved on **any** `StorageDead`, so when it
   processes the body-block `StorageDead(ش2)` before the cleanup-block `Drop(ش2)`, the
   local is treated as already-moved (`DropStyle::Dead`) and the needed drop is pruned.

Consequence: a `Drop`-class local can lose its drop purely because of *where* its
`StorageDead` lands relative to its `Drop`. This is a genuine drop-scheduling defect
in `ast_to_mir`, **orthogonal to and predating** the move carrier (the retired
`needs_drop` heuristic and all prior gate work are unaffected by it). The Gate is
**correct** to flag it as a missing drop.

It is **not fixed in this increment** (scope: move carrier only; a drop-schedule change
would touch an unrelated subsystem). The dedicated test
`path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect` **pins
the finding** so the move carrier is neither silently credited with nor blamed for it.

The positive `Accept` proof is therefore carried by a program that is both a genuine
`Move`-class transfer **and** drop-clean: `path_b_positive_represented_transfer_accepts`
(`دالة الرئيسيه() -> نص { متغير أ = "بيكل"; أرجع أ }` → all obligations Satisfied,
`Accept`, "1 true Move").

## 8. Follow-ups (recorded, not addressed)

1. **Borrow-table analog** (`OGA-BORROW` / provenance) — the 25 pre-existing
   `ownership_gate` failures. Out of scope this increment.
2. **Drop-schedule defect** (§7) — align the function-body `StorageDead` emission with
   the cleanup-block `Drop` emission (or make `drop_elaboration` location-aware w.r.t.
   `StorageDead`) so a needed drop is not pruned by a preceding `StorageDead`.
3. **Closure-capture host** at `ast_to_mir.rs:5277` — left as a `Move` with no fact so
   it fails closed; needs a fact host or a safe demotion.
4. **Optimization-vs-record-location robustness** — `optimize_mir`
   (`dead_code_elimination` etc.) reindexes statements and can delete the emitted
   `Operand::Move` while the `MirMoveRecord` survives. `OGA-MOVE` is served by the
   record (authority-correct), but record `location` fields can desync from the final
   MIR. Re-anchor records post-optimization (or make DCE record-aware).
5. **Path B drop-record emission** — the post-elaboration snapshot in §2 is the
   authority; consider whether `drop_all_active_locals` should stop emitting drops that
   `drop_elaboration` later prunes (related to follow-up 2).

## 9. Verification limits

- No LLVM toolchain suitable for the end-to-end binary exists in this environment; the
  LLVM-blocked end-to-end run was **not** retried. This report deliberately makes **no**
  end-to-end claim.
- All results above are from `cargo test --lib` unit runs actually executed via the stub
  linker recipe and `cargo check --bin shahin`.

## 10. Hygiene

- No git stage/commit/push/merge/rebase/reset/clean/stash was performed.
- No temporary debug instrumentation remains in the tree.
- One evidence report (this file) added under `docs/compiler/`.
- Stopping here for architectural review.
