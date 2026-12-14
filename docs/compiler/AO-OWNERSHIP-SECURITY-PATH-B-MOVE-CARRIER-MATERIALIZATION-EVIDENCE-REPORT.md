# AO-OWNERSHIP-SECURITY — Path B Move-Fact Coverage: an Unmaterialized Canonical Move Carrier Must Be `Unavailable`, Never a Vacuous `Satisfied` (Blocker C)

**Date:** 2026-10-12
**Increment:** AO-OWNERSHIP-SECURITY — Path B (`ast_to_mir`) move-fact coverage: one proven defect, one narrow sound fix, evidence; **STOP after**
**Files changed:** `wtd/src/ownership_gate.rs`, `wtd/src/semantic_arena.rs`, `wtd/src/main.rs`
**Status:** FIXED — unit-runtime VERIFIED (no LLVM-driven end-to-end run is possible in this environment)

---

## 1. Objective and scope

Determine, **from the actual execution path**, whether Path B (`ast_to_mir` — the *default*
production MIR path, because `--arena` is opt-in) can emit **`OGA-MOVE = Satisfied`** while a
genuine canonical move exists with **no verifiable MIR representation**. Prove it or drop it;
fix only if established.

To answer it we had to inspect, in `src/main.rs`, the Path B block that runs the gate
immediately before `generate_ir_from_mir`, the `OwnershipInput` it builds, and how
`src/ownership_gate.rs` consumes the canonical move table (`evaluate` → `evaluate_uam` /
`evaluate_move`). The result is a proven defect plus the narrowest sound closure. No general
ownership/NLL/DROP review; the accepted loop fix and `OGA-DBLFREE-R3` fix are untouched.

The gate is the **sole verdict authority** over the shipping MIR:
`PassContext.ownership_gate_report.verdict` only. Doctrine (UAM-R0 §0/§3/§8, MOVE-R0 §4.2/B3)
is explicit: **an absent / near-empty authority carrier ⇒ `Unavailable`, never `Satisfied`.**
A detector that reports `Satisfied` on a program whose genuine move it holds **zero** evidence
about is therefore a soundness defect on its own.

---

## 2. The defect — Blocker C (code-level root cause)

The canonical move carrier (`SemanticArena::move_facts` / `move_fact_ids`) is **materialized
only on the arena path**:

* `SemanticArena::analyze` (`src/semantic_arena.rs:1273`) calls
  `SemanticArena::materialize_move_facts` (`:3870`), which walks the `Arena<Node>` and records
  the golden `MoveFact`s.
* Path B calls `analyze_with_arena` (`src/semantic/mod.rs:2893`), which runs `analyze_inner`
  and **never** calls `materialize_move_facts`. Path B has **no `Arena<Node>`**, so it cannot:
  `materialize_move_facts(&mut self, arena: &Arena<Node>, root: NodeId)` requires one.

Path B then builds `OwnershipInput` (`src/main.rs:2393`) from a **present but empty** table:

```rust
canonical_move: Some(CanonicalMoveTable { move_facts: sema_arena.move_facts.clone(),
                                           move_fact_ids: sema_arena.move_fact_ids.clone(), ... })
```

The Gate's `evaluate` (`src/ownership_gate.rs`) matches only on presence:

```rust
let mov = match &self.input.canonical_move {
    Some(table) => self.evaluate_move(mir_functions, table),   // empty ⇒ vacuous Satisfied
    None => /* Unavailable */,
};
```

So a **present-but-empty, never-materialized** carrier is consumed as an authoritative empty
table. `evaluate_move` then finds `0` emitted Moves (part 1) and `0` canonical facts to serve
(part 2) and reports **`Satisfied`** — while the source program contains a genuine move the
legacy MIR does not represent at all.

The same holds for `OGA-UAM` (same table), on the arena-only authority channel.

---

## 3. Reproduction — evidence BEFORE the fix

A temporary probe (since removed) drove the **real** Path B pipeline
(`SemanticAnalyzer::with_stdlib(get_stdlib_header(None))` + `set_pool` + `analyze_with_arena` +
`generate_mir_from_program`) side-by-side with Path A (`golden_drive`), then ran
`OwnershipForward::new(input).evaluate(&mir)`.

Program `struct_literal_field` — `هيكل م { اسم: نص } دالة المعالجه() { متغير س = "حي" متغير ص = م { اسم: س } اطبع_نص(ص.اسم) }`:

| path | canonical `move_facts` | classes | emitted `Move` | `MirMoveRecord`s | `OGA-MOVE` | overall |
|---|---|---|---|---|---|---|
| **Path A** (arena) | **1** | `["Move"]` | 1 | 1 | **Satisfied** | **Accept** |
| **Path B** (`ast_to_mir`) | **0** | — | **0** | **0** | **`Satisfied`** | Reject (only because `OGA-DROP = Failed`) |

Path A proves a genuine move-class transfer exists. Path B's shipping MIR for the *same*
program (full dump, local 0 = `س`, a `Move`-class `نص`):

```
Assign(Local { local: 1 }, StructConstruct {
    result_ty: TypeId(0), struct_type: "م",
    fields: [ ("اسم", Copy(TypeId(7), Local { local: 0, projection: [] })) ],   // <-- Copy of a MOVE-class place
})
...
Assign(Local { local: 2 }, FieldAccess { object: Copy(TypeId(17), Local { local: 1 }), ... })
terminator Call { func: print_str, args: [ Copy(TypeId(7), Local { local: 2 }) ] }
... move_records: [], drop_records: []
```

* The moved `س` is consumed by **`Operand::Copy`** (the contract's *"copy class produced where
  the authority says move"*), and the function carries **zero** `MirMoveRecord`s and **zero**
  `Operand::Move`s.
* Yet `OGA-MOVE = Satisfied`, reason *"0 true Move(s) class-verified … 0 false-Move(s); 0
  false-Copy(s); 0 evidence gap(s)"*.
* `assign_field` (`ص.اسم = س`) is the same class of failure (`facts=0`, `emitted=0`; the move
  is dropped entirely — the field is re-initialized from a duplicated `Constant`).

The `Reject` on this fixture is driven **solely** by `OGA-DROP = Failed` (an unrelated,
pre-existing dropless-pipeline artifact). **The OGA-MOVE hole is masked by an unrelated drop
failure, not by a sound ownership verdict.**

**Contrast (requirement §3) — an existing fact with a *missing* MIR record IS caught:**
`field_move` (`متغير الاسم = ملف.اسم`) has Path A `facts=1, emitted=0, records=0` →
`OGA-MOVE = Failed → Reject`. So an arena-transported fact with no representation is
correctly rejected; only the **untransported** (Path B) fact escapes.

**Contrast (requirement §3) — a valid case needing *no* record stays green:** a genuinely
move-free program (e.g. `BORROW_FIXTURE` / a materialized **empty** carrier) is
`OGA-MOVE = Satisfied → Accept`. Emptiness itself is not the defect; **the absence of
materialization is.**

---

## 4. The binding proof

A unit test added in this increment (`legacy_analyze_with_arena_never_materializes_move_carrier`)
drives the real legacy analyzer and asserts the producer-side state directly:

```rust
analyzer.analyze_with_arena(&normalized, &mut arena);
assert!(!arena.move_facts_materialized, "legacy `analyze_with_arena` must NOT mark the move carrier materialized");
```

The producer now records whether the carrier was materialized
(`SemanticArena::move_facts_materialized`, set in `materialize_move_facts`), and the driver
transports exactly that state. Path B therefore hands the Gate `materialized = false` — the
state the negative test pins.

---

## 5. The fix (narrow, sound)

Three small, cohesive edits; no redesign, no new authority, no 1:1 fact↔record rule.

1. **Producer flag** (`src/semantic_arena.rs`): `pub move_facts_materialized: bool`, default
   `false`, set `true` at the top of `materialize_move_facts` (before the idempotence
   short-circuit). Honest signal: reaching the materializer means the carrier is
   authority-grade, even if empty.

2. **Gate** (`src/ownership_gate.rs`): `CanonicalMoveTable` gains `pub materialized: bool`.
   `evaluate`'s two `canonical_move` matches become

   ```rust
   Some(table) if table.materialized => self.evaluate_*(mir_functions, table),
   _ => /* Unavailable (missing OR present-but-unmaterialized) */,
   ```

   so an **unmaterialized carrier is ABSENT authority** → `OGA-UAM` / `OGA-MOVE`
   `Unavailable` (distinct reason strings for "missing" vs "present-but-unmaterialized"). This
   is the doctrine's rule made explicit; the gate owns the invariant, not just the driver
   convention.

3. **Driver** (`src/main.rs`): Path A passes `materialized: sema.move_facts_materialized`
   (`true` — `analyze()` materializes); Path B passes
   `materialized: sema_arena.move_facts_materialized` (`false`).

Existing construction sites were updated to `materialized: true` (they all intend an
authoritative carrier) or `CanonicalMoveTable { materialized: true, ..Default::default() }`;
this is behavior-preserving for every one of them.

### 5.1 Necessary enabling fix (separate, pre-existing wiring defect)

While verifying the Path B binding, `cargo check --bin shahin` failed with
`error[E0432]: unresolved import crate::ownership_gate` (×2, at `main.rs:1826` and `:2375`).
`main.rs` re-exports every library module it uses (`pub use shahin::ownership;` …) but the
gate blocks — which are **uncommitted prior work** (`HEAD:wtd/src/main.rs` and the audit
bundle contain no `ownership_gate` at all) — reference `crate::ownership_gate`, which is not
re-exported. **The binary therefore never compiled, and the entire gate (both paths) was
dead-wired.** The task's stated premise ("Path B is the default production path" with gate
enforcement present) was not actually reachable in the product.

One line restores reachability, matching the file's own pattern:

```rust
pub use shahin::ownership_gate;
```

This is not the OGA-MOVE fix itself; it is what makes **any** gate reachable, and hence what
makes the Path B fix real. It is reported separately for honesty about scope.

**Before:** `cargo check --bins` → `error: could not compile shahin (bin "shahin") due to 2 previous errors`.
**After:** `cargo check --bin shahin` and `cargo check --bins --lib` → `Finished` (exit 0).

---

## 6. Verification — evidence AFTER the fix

Environment-only recipe (no repo change): `SHAHIN_LLVM_PREFIX=<llvmstub>`,
`LIB=<dummy_libs>`, `RUSTFLAGS="-C linker=rust-lld -C link-arg=/INCLUDE:_tls_used -C
link-arg=<crt_stub objs>"`, toolchain `stable-x86_64-pc-windows-msvc`,
`cargo test --lib <filter> -- --nocapture`.

### 6.1 New regression tests (real compiler structures)

`mod tests` (`MirFunction` / `BasicBlock` / `Instruction::Assign` / `Rvalue::StructConstruct` /
`Operand::Copy` / `MirMoveRecord` / `TypePropertyMap` / `CanonicalMoveTable`):

| test | role | result |
|---|---|---|
| `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied` | **NEGATIVE (invalid state)** — the exact Path B shape (present+empty+unmaterialized) and a non-empty unmaterialized carrier ⇒ `OGA-UAM`/`OGA-MOVE` **Unavailable**, verdict ≠ Accept | **ok** |
| `materialized_move_carrier_positive_control_still_authoritative` | **POSITIVE CONTROL** — same MIR with `materialized: true` ⇒ `OGA-UAM`/`OGA-MOVE` **Satisfied** (the discriminator is materialization, not emptiness) | **ok** |
| `legacy_analyze_with_arena_never_materializes_move_carrier` | **BINDING PROOF** — the legacy path leaves `move_facts_materialized == false` | **ok** |

**Before/after discriminator:** the *same* gate input with `materialized: false` → `Unavailable`;
with `materialized: true` → `Satisfied`. Before this fix the field did not exist and the code
took the `true` branch unconditionally — i.e. the "after-Before" (probe, §3) is
`OGA-MOVE = Satisfied`, and the "after" is `Unavailable`.

### 6.2 Full module — no regression

`cargo test --lib ownership_gate::tests`:

| | passed | failed | total |
|---|---|---|---|
| recorded baseline (this task) | 74 | 25 | 99 |
| **after this increment** | **77** | **25** | **102** |

The `+3` are the new tests above. The **failure set is byte-identical before and after**
(programmatic set comparison of the two runs: `25` = `25`, zero added, zero removed). The 25
pre-existing failures are listed in full in §7 — none is hidden. The two test sites that
relied on `CanonicalMoveTable::default()` now use `materialized: true` to preserve their
original intent.

The three new tests are also confirmed individually (`--lib carrier` → `9 passed; 0 failed`).

---

## 7. Pre-existing failures (unchanged, not accepted as permanent)

25 `ownership_gate::tests` failures, identical with and without this fix, all borrow /
NLL / OGA-07 / canonical-identity:

`ac_borrow_canonical_borrow_is_bound_and_satisfied`,
`ac_borrow_copy_move_drop_interplay_does_not_distort_evidence`,
`ac_borrow_detector_abhors_identity_mismatch_outside_official_pipeline`,
`ac_borrow_field_projection_binds_with_exact_row_and_satisfies`,
`ac_borrow_force_remains_consequence_only`,
`ac_borrow_golden_fact_unmaterialized_is_false_promise_reject`,
`ac_borrow_multiple_borrows_resolve_with_full_classification`,
`ac_borrow_never_reverses_the_move_verdict`,
`ac_borrow_never_reverses_the_uam_verdict`,
`ac_nll_missing_markers_is_unavailable_not_satisfied`,
`ac_nll_satisfied_does_not_imply_overall_accept`,
`ac_nll_storage_dead_crossing_rejects_with_concrete_evidence`,
`ac_uam_empty_golden_table_is_valid_authority_input`,
`ac_uam_missing_canonical_move_is_unavailable_not_fabricated`,
`b1_borrow_field_with_no_exact_row_is_gap_not_false_record`,
`b1_borrow_golden_field_reference_channel_silence_is_gap_not_false_record`,
`b23_oga07_strict_unification_field_borrow_is_reject`,
`contract_12_obligation_surface_is_explicit`,
`double_free_clean_fixture_resolves_satisfied_after_closure`,
`e5_borrow_has_canonical_provenance`,
`e8_oga_07_diagnostic_carries_hierarchy_and_location`,
`invalid_fact_id_hard_rejects_oga_07`,
`pristine_fixture_accept_is_fully_detector_verified`,
`run_pass_accept_maps_to_success_after_dblfree_closure`,
`stripped_provenance_hard_rejects_oga_07`.

No safety test was weakened or removed; no unrelated borrow/NLL/canonical-identity test was
modified.

---

## 8. Change scope and file integrity

| file | change |
|---|---|
| `src/semantic_arena.rs` | `+ SemanticArena::move_facts_materialized` field, init `false`, set `true` in `materialize_move_facts` |
| `src/ownership_gate.rs` | `+ CanonicalMoveTable::materialized` field + docs; `+` two `Unavailable` reason consts; `+` materialization guard on the `OGA-UAM` / `OGA-MOVE` matches; test sites updated; `+` 3 regression tests + helpers; `−` temporary probe |
| `src/main.rs` | Path A / Path B pass `materialized:`; `+ pub use shahin::ownership_gate;` (§5.1) |

Integrity re-verified after all edits:

* `ownership_gate.rs` — valid **UTF-8**, single **BOM**, **CRLF** (7146 CRLF, 0 bare LF),
  354,563 bytes, 7,146 lines, **88** Arabic-bearing lines (unchanged text preserved; the 9 new
  Arabic lines are literal Shahin source inside the regression tests);
* `semantic_arena.rs` — valid UTF-8, CRLF (no BOM, as before), 494 Arabic lines;
* `main.rs` — valid UTF-8, single BOM, CRLF;
* all temporary probe scaffolding **removed** (`zzz_probe_pathb_move_fact_coverage`,
  `zzz_pathb_drive`, `zzz_class_of`; verified `zzz|dbg_|fails =` = 0 matches);
* `--force` is still **not** consulted by either production gate block.

No Git operation was performed (no stage/commit/push/merge/rebase/clean/stash). All work is
uncommitted on `milestone/i9.3` (HEAD `7642a68`).

---

## 9. Honesty and residual limitations

* **Verification level.** This is **unit-runtime** verification (`cargo test --lib` with the
  stub link recipe) plus `cargo check` for the binary. No LLVM 18.1 toolchain is present, so
  **no** end-to-end (compile → gate → codegen) run was performed. Nothing here is claimed as an
  executed end-to-end test.
* **Blast radius (intended, documented).** With the fix, **Path B always resolves `OGA-UAM` and
  `OGA-MOVE` `Unavailable`**, so the default production path halts with **exit 2** for *every*
  program until Path B materializes its own carrier — this is the doctrine's consequence
  (absent carrier ⇒ `Unavailable`), not a regression. It will contradict the Path B **ACCEPT**
  assertions in `tests/ownership_gate_e2e_halt.rs` (`simple_test.sha`, `b23_probe_borrow.sha`);
  that crate is **not runnable here** (`rust-lld` link failure, no LLVM 18.1 — not retried), so
  those expectations are flagged for a follow-up decision rather than silently changed.
* **Related, untreated gap (borrow analog).** Path B's `canonical` borrow table is likewise
  empty/unmaterialized. It is *not* fixed here (scope = move coverage). It is partially
  backstopped by `OGA-PROV` (which independently flags MIR borrow records lacking canonical
  provenance) — unlike moves, which have no separate provenance obligation, which is precisely
  why the move hole existed. The borrow carrier deserves the same materialization marker in a
  subsequent increment.
* **Why not a gate-side "Move-class Copy" detector.** Path B emits
  `Copy(Move-class place)` inside `StructConstruct` — a *nominally* false-Copy — but a
  fact-free detector cannot distinguish a real transferring Copy from a legitimate read (e.g.
  `print_str(Copy(Str temp))`), and the contract defines false-Copy relative to a golden
  `MoveFact`. Such a detector would be new, unsound semantics, not a contract-closure; the
  materialization marker is the doctrine-aligned fix. No 1:1 fact↔record relation is imposed.
* **The enabling fix (§5.1)** is a wiring repair, not an ownership-semantics change; it was
  required for the gate (and this fix) to be reachable in the product at all.

---

## 10. Not done / open (unchanged by this increment)

* **B2** (Path B cross-path `StableMoveId` identity) and **B3** (explicit end-to-end gate
  consumption) remain open; normalization-aware mapping still unresolved.
* The **25 pre-existing** `ownership_gate` failures (borrow / NLL / provenance /
  canonical-identity) remain — **not** accepted as permanent; untouched by this increment and
  identical with/without the fix.
* Path B carrier materialization (so that the default path can eventually `Accept` again) is a
  follow-up; a *sound* materializer needs its own arena/fact source on the legacy path.
* Integration crates `tests/ownership_provable_move_arena_test.rs` and
  `tests/e10_collection_contracts.rs` still have pre-existing compile errors
  (`shahin::ast::LetStatement`, `ArenaTypeKind::List/Map`) unrelated to the gate; `--lib` is
  unaffected.
