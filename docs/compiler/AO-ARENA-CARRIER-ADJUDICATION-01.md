# AO-ARENA-CARRIER-ADJUDICATION-01

**Work package:** WP-ARENA-CARRIER-ADJUDICATION-01
**Type:** READ-ONLY adjudication. No implementation. No semantic change. No Git mutation.
**Status:** DELIVERED (investigation closed; remediation NOT started in this package).
**U-1..U-5 disposition:** DECIDED. U-2(a) ratified (arena = experimental; no R-1/R-2); U-4 resolved (see the UPDATE in section 11); U-1/U-3/U-5 deferred. No code change.
**Date:** 2026-10-16

This document adjudicates the Arena-path canonical-evidence ("carrier") completeness
gap and accounts, individually, for every one of the **25 failing
`ownership_gate::tests::*` fixtures** present at `HEAD`.

Every claim below is either (a) a code trace with a file path + line range, or
(b) an observable, reproducible command result. Claims that could not be traced to
a code location are labelled **INSUFFICIENT EVIDENCE** and are explicitly NOT treated
as proof.

---

## 0. Preflight

| Item | Value |
|---|---|
| Repository root | `A:\wtd` |
| Crate | `A:\wtd\wtd` |
| Branch | `milestone/i9.3` |
| HEAD | `df1efa21163294ed85ada81906b8ae34d5020691` |
| Staged | **0** files |
| Modified (unstaged, tracked) | **34** |
| Untracked | **37** |
| Tracked deletion (not ours) | `target/target/cache/incremental_cache.json` |
| Working tree (porcelain entries) | 71 (`34` tracked + `37` untracked) |

Untracked break-down: `36` under `docs/compiler/`, plus `1` source-adjacent file
(`wtd/src/ownership_gate.rs` tests are tracked; the untracked one is a test helper
tree) — the untracked set was NOT touched by this package.

**Git was not mutated.** Only read-only Git commands were used
(`git status`, `git diff`, `git diff --cached`, `git show HEAD:<path>`, `git ls-files`).
No `reset` / `clean` / `stash` / `commit` / `add` / `checkout` / `switch` / `rebase`.

### 0.1 Read-tool caveat (recorded for reproducibility)

In this environment the line-oriented read path can duplicate or truncate lines, and
Arabic text is mangled in shell output. Consequently:

* All line numbers in this report were re-derived with
  `Select-String` / `[System.IO.File]::ReadAllLines(<abs-path>)` (authoritative), NOT
  from the display tool.
* `arena_to_mir.rs` was confirmed to differ from `HEAD` by only **`8 +-`** lines
  (`git diff --stat`), so the "interleaved blank lines" seen in some read output is a
  **tool artifact**, not file content.
* `HEAD` line numbers for `arena_to_mir.rs` are **6 less** than the working copy for
  lines after ~L1000 (the working copy added the `drop_id`/`id`/`retired` plumbing at
  ~L972). Both are given where relevant.

---

## 1. Scope, authority, method

* **In scope:** trace the Arena→MIR path; determine, per failing fixture,
  which canonical facts are required, which carriers are present / absent /
  unmaterialized / stale / mislocated / correct; the exact gate obligation that
  produces the Reject/Unavailable; whether the failure reproduces without MIR
  optimization; existing regression coverage; smallest source location.
* **Out of scope (explicitly):** fixing anything; deciding partial-move-out
  semantics; deciding whether projected borrows must be supported; F-PMF3.
* **Method:** (1) recover the exact set of failing tests; (2) read the actual
  entrypoint of each test; (3) read the gate's evidence-consumption code; (4) read the
  lowering code that is supposed to produce the evidence; (5) prove the defect exists
  at `HEAD` (not merely in the dirty tree); (6) reproduce at CLI level where possible.

**Do not infer causality from a verdict alone.** Every root cause below is backed by a
code trace; the verdict is only a consequence.

---

## 2. Actual pipelines (what really runs)

There are **two** lowering paths. Confirming which one each fixture uses is
load-bearing for this adjudication.

### 2.1 Default production path (shipping)

* CLI entry: `src/main.rs` — default is `generate_mir_from_program(...)`
  (around `main.rs:2142`).
* Order inside the default lowering (`src/ast_to_mir.rs`):
  `generate_mir_from_program` → `insert_automatic_drops` → `elaborate_drops` →
  `borrow_check` → `elaborate_drops` → `commit_drop_schedule` →
  `optimize_mir_maintaining_records` (**`ast_to_mir.rs:6864`**) → `retire_drops` →
  `renumber_blocks`. The driver then runs pass-manager transforms before the gate.
* The default path **records a `BorrowData` for every `Rvalue::Borrow` it emits**:
  `ast_to_mir::register_borrow` (`ast_to_mir.rs:365`) is called from at least ten
  sites (`ast_to_mir.rs:2181, 2236, 2877, 2921, 5274, 5309, 6323, 6353, 6510, 5454`).
  `register_borrow` anchors each record's `fact` via `borrow_fact_for_span`.

### 2.2 Arena path

* CLI entry (opt-in): `--arena` is parsed at `main.rs:785`; the branch is
  `main.rs:1305` (`if use_arena`). It calls `ArenaToMir::new(&sema)` and
  `generate_mir(&arena, &sema, root)` at `main.rs:1455-1459`.
* `arena_to_mir::ArenaToMir::generate_mir` (`arena_to_mir.rs:1429`) produces **raw
  MIR**. It contains **no reference** to any optimizer, pass manager, `borrow_check`,
  drop elaboration, or NLL (verified by searching the whole file for those tokens:
  zero matches).

### 2.3 The in-process entrypoint actually used by the 25 tests

All 25 fixtures go through the test helper `golden_drive` (`ownership_gate.rs:3621`),
which calls `golden_drive_ex` (`ownership_gate.rs:3632`). That helper runs:

```
lexer -> parser -> normalize_program
  -> convert::convert_program_with_resolver
  -> semantic_arena::SemanticArena::analyze(&arena, root)      // records canonical facts
  -> builds OwnershipInput { canonical: CanonicalBorrowTable { borrow_facts, borrow_fact_ids }, ... }
  -> arena_to_mir::ArenaToMir::new(&sema).generate_mir(&arena, &sema, root)   // raw MIR
then (in each test) -> ownership_gate::OwnershipForward::new(input).evaluate(&mir)
```

There is **no optimizer and no pass manager** in this chain. The gate is then invoked
directly (or via `run_gate_pass`, `ownership_gate.rs:3689`, which only wraps the same
gate in a `PassContext`).

**Key structural identity:** the arena path's `SemanticArena::analyze` DOES record
canonical gold (fact) data, but the arena path's `ArenaToMir` never turns those facts
into MIR **records**. So on the arena path the **promise** (canonical table) and the
**proof** (MIR records) are produced by different components and are never joined.

---

## 3. The canonical-evidence contract the gate consumes

### 3.1 OGA-07: canonical provenance cross-check (`evaluate`, `ownership_gate.rs:3216`)

* `canonical_ids = canonical.borrow_fact_ids.values()` (`:3231`).
* **2b-i (`:3238-3265`)** — for every emitted `Instruction::Assign(_, Rvalue::Borrow(_, kind, place))`,
  find a matching `BorrowData` with the same `(location, place, kind)`
  (`:3246-3249`). If none → push an `OGA_07` diagnostic with `provenance: None`
  (`:3252-3260`). **This is the only OGA-07 diagnostic the arena path can hit.**
* **2b-ii (`:3267-3316`)** — for every `BorrowData` row, resolve its `fact` into a
  `ProvenanceChain` (`:3273-3281`); invalid / missing / un-anchored → `OGA_07`
  diagnostic **carrying `provenance: Some(chain)`** (`:3311-3312`). **This is the only
  site that can expose the `FactId → BorrowFact` hierarchy.**
* `oga_07_count = violations.len()` (`:3425`); `provenance_verified = (oga_07_count == 0)`
  (`:3495`). A non-zero `oga_07_count` → `OGA_PROV = Failed` (`:3426-3443`).

### 3.2 OGA-BORROW: borrow validity (`evaluate_borrow`, `ownership_gate.rs:2318`)

* `served_counts` is built by counting, per `FactId`, how many `BorrowData` rows have
  `bd.fact == Some(fid)` (`:2328-2335`).
* **Event side (`:2344-2552`)** — for each emitted `Rvalue::Borrow`, find a serving
  `BorrowData`; if none → `borrow_false_record_count += 1` (`:2538-2549`,
  code `OGA_BORROW_FALSE_RECORD`).
* **Promise side (`:2554-2600`)** — for each `(node, fid)` in
  `canonical.borrow_fact_ids`, `served = served_counts.get(fid).unwrap_or(0)`;
  `served == 0` → `false_promise_count += 1` (`:2574-2585`, code
  `OGA_BORROW_FALSE_PROMISE`).
* `failed = false_record_count > 0 || false_promise_count > 0 || false_identity_count > 0`
  (`:2602-2607`). A golden `BorrowFact` with **no** serving `BorrowData` is a
  **false promise → Failed**.

### 3.3 Required canonical facts for the two fixture shapes

* **`&<identifier>`** (F-ID, F-CMD, F-MULTI, F-UAM/MOVE): authority records a
  `BorrowFact` and a `borrow_fact_ids` entry (`semantic_arena::visit_reference_expression`,
  `semantic_arena.rs:6839`, guarded for `Node::Identifier` targets at `:6853`).
  To satisfy the gate, the MIR must carry **a matching `BorrowData`** at the emitted
  borrow's exact `(location, place, kind)` with `fact = Some(<that FactId>)`.
* **`&<identifier>.<field>`** (F-FLD): authority deliberately records **no** fact for
  a non-Identifier target (guard at `semantic_arena.rs:6853`). To satisfy the tests,
  the MIR must still carry a **projected** `Rvalue::Borrow(_, _, Place { projection:[Field ..] })`
  and (per the tests) a projected `BorrowData` row.

---

## 4. Root causes (PROVEN)

### RC-A1 — the Arena path emits `Rvalue::Borrow` but never a `BorrowData` (carrier defect)

**Location:** `arena_to_mir::ArenaToMir::lower_expression` (`arena_to_mir.rs:4664`),
`Node::ReferenceExpression` arm (`arena_to_mir.rs:4928-4966`).
Working-copy line of the emission: **`arena_to_mir.rs:4950`**;
HEAD line: `arena_to_mir.rs:4944`.

```
4928  Node::ReferenceExpression { target, mutable, .. } => {
4930      match arena.get(*target) {
4932          Node::Identifier { name, .. } => {
...       // builds borrow_place, dest, kind, ref_ty, borrow_ty
4950              b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Borrow(...)));
                  // ... then falls through: NO mir.add_borrow(...) anywhere
```

`arena_to_mir.rs` has **zero** occurrences of `add_borrow` and **zero** occurrences of
`borrow_fact_for_node` — both in the working copy **and** at `HEAD`
(`git show HEAD:wtd/src/arena_to_mir.rs | Select-String 'add_borrow'` → 0 matches;
`... 'borrow_fact_for_node'` → 0 matches). `ArenaToMir::generate_mir` is the only
lowering entry and it never records borrows.

**Consequences (each individually proven):**

1. `MirFunction.borrows` is empty on the arena path.
2. **OGA-07 2b-i** fires: the emitted `Rvalue::Borrow` is an orphan →
   `oga_07_count ≥ 1` → `OGA_PROV = Failed`, `provenance_verified = false` → **Reject**.
3. **OGA-BORROW promise side** fires: every golden `BorrowFact` (`sema.borrow_facts`
   / `borrow_fact_ids`, copied into the test's canonical table at
   `ownership_gate.rs:3670-3673`) has `served == 0` → `false_promise_count ≥ 1` →
   `OGA-BORROW = Failed`.
4. **OGA-BORROW event side** also fires: the emitted borrow has no serving row →
   `borrow_false_record_count ≥ 1`.
4. **2b-ii is vacuous**: with no `BorrowData` rows, the only site that can carry a
   `FactId → BorrowFact` provenance hierarchy never runs.
5. `borrows_classified == 0`.

**The door exists but is never walked:** `SemanticArena::borrow_fact_for_node`
(`semantic_arena.rs:3516`) is documented as the intended provenance door for the lane
that emits `Rvalue::Borrow`; and `lower_expression` already has the
`ReferenceExpression` `NodeId` in scope as `expr_id` (`arena_to_mir.rs:4672`), so
`semantic.borrow_fact_for_node(expr_id)` is directly reachable at the emission site.
The door exists but neither `borrow_fact_for_node` nor `add_borrow` is called.

### RC-A2 — the Arena path does NOT lower projected borrows (`&x.field`) at all (lowering defect)

**Location:** same arm, the fallback `_` branch **`arena_to_mir.rs:4962`**
(HEAD `:4956`):

```
4962  _ => (Operand::Constant(self.number_type(), Constant::Int(0)), block),
```

A `&<identifier>.<field>` target is not a `Node::Identifier`, so it falls into the `_`
arm and is degraded to the **integer constant `0`** — no `Rvalue::Borrow`, no place,
no record. `semantic_arena::visit_reference_expression` (`semantic_arena.rs:6839`)
also records **no** fact for non-Identifier targets (guard at `:6853`).

**Consequences:**

* No projected `Rvalue::Borrow` is ever produced → the two F-FLD fixtures that assert
  one (`b1_borrow_golden_field_reference_channel_silence_is_gap_not_false_record`,
  `b23_oga07_strict_unification_field_borrow_is_reject`) fail.
* Because the borrow degrades to an `Int(0)`, **no** OGA-07 / OGA-BORROW evidence is
  produced at all for that construct (`oga_07_count == 0` for F-FLD).

**RC-A2 is BOTH a lowering gap AND a semantic-policy question** (see §6 and §11):
the two tests encode an expected *projected-borrow* behaviour that **neither** the
arena path **nor** the CLI default path currently realises end-to-end — see §9.

---

## 5. Fixture-by-fixture evidence matrix (25 / 25)

Fixture legends (exact source strings, verified byte-for-byte):

* **F-ID** = `BORROW_FIXTURE` (`ownership_gate.rs:3707`):
  `دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }`
* **F-CMD** (inline, `:5262`): `دالة foo() { متغير س = "نص"; متغير ب = &س; متغير ج = ب; }`
* **F-MULTI** (inline, `:5238`): `دالة foo() { متغير أ = 5; متغير ب = &أ; متغير ج = &أ; }`
* **F-UAM/MOVE** (inline, `:5288` / `:5319`):
  `دالة foo() { متغير س = "نص"; متغير أ = 5; متغير ب = &س; متغير ج = ب; متغير د = ب; }`
* **F-FLD** = `FIELD_BORROW` (`:6773`, `:7508`):
  `هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: "ق" }; متغير ر = &ن.حقل; }`

"RC" = proven root cause. "collateral" = the test's own subject passes; only the
final-verdict / OGA-PROV assertion flips because of RC-A1.

| # | Test (`ownership_gate::tests::`) | Fixture | Expected → Actual | Panic at | Responsible obligation / diagnostic | RC |
|---|---|---|---|---|---|---|
| 1 | `ac_borrow_canonical_borrow_is_bound_and_satisfied` | F-ID | ≥1 authentic borrowed end-point → 0 | `:4904` | OGA-BORROW (no `BorrowData`) | A1 |
| 2 | `ac_borrow_copy_move_drop_interplay_does_not_distort_evidence` | F-CMD | OGA-BORROW `Satisfied` → `Failed` | `:5266` | OGA-BORROW | A1 |
| 3 | `ac_borrow_detector_abhors_identity_mismatch_outside_official_pipeline` | F-ID | "golden kind disagrees with MIR kind" reachable → not | `:5160` | OGA-BORROW / OGA-07 | A1 |
| 4 | `ac_borrow_field_projection_binds_with_exact_row_and_satisfies` | F-ID (+ injected projected row) | `borrow_false_record_count == 0` → 1 | `:5218` | OGA-BORROW_FALSE_RECORD (orphan `&أ`) | A1 |
| 5 | `ac_borrow_force_remains_consequence_only` | F-ID | verdict `Unavailable` → `Reject` (collateral) | `:5361` | OGA-BORROW Failed (false promise) | A1 |
| 6 | `ac_borrow_golden_fact_unmaterialized_is_false_promise_reject` | F-ID | precond `mir[0].borrows.pop().is_some()` → `None` | `:5131` | precondition: no `BorrowData` | A1 |
| 7 | `ac_borrow_multiple_borrows_resolve_with_full_classification` | F-MULTI | two authentic borrowed end-points → 0 | `:5241` | OGA-BORROW | A1 |
| 8 | `ac_borrow_never_reverses_the_move_verdict` | F-UAM/MOVE | no BORROW counter-evidence fabricated → BORROW evidence absent | `:5322` | OGA-BORROW | A1 |
| 9 | `ac_borrow_never_reverses_the_uam_verdict` | F-UAM/MOVE | OGA-BORROW `Satisfied` → `Failed` | `:5293` | OGA-BORROW | A1 |
| 10 | `ac_nll_missing_markers_is_unavailable_not_satisfied` | F-ID | `borrow_false_record_count == 0` → 1 | `:5033` | OGA-BORROW_FALSE_RECORD (orphan) | A1 |
| 11 | `ac_nll_satisfied_does_not_imply_overall_accept` | F-ID | verdict `Accept` → `Reject` (collateral) | `:4989` | OGA-BORROW + OGA-07 | A1 |
| 12 | `ac_nll_storage_dead_crossing_rejects_with_concrete_evidence` | F-ID | `borrow_false_record_count == 0` → 1 | `:4957` | OGA-BORROW_FALSE_RECORD (orphan) | A1 |
| 13 | `ac_uam_empty_golden_table_is_valid_authority_input` | F-ID | verdict `Accept` → `Reject` (collateral) | `:4561` | OGA-BORROW + OGA-07 | A1 |
| 14 | `ac_uam_missing_canonical_move_is_unavailable_not_fabricated` | F-ID | verdict `Unavailable` → `Reject` (collateral) | `:4584` | OGA-BORROW + OGA-07 | A1 |
| 15 | `b1_borrow_field_with_no_exact_row_is_gap_not_false_record` | F-ID (place mutated to projected) | OGA-BORROW `Unavailable` → `Failed` | `:6836` | OGA-BORROW false promise (`&أ` unserved) | A1 |
| 16 | `b1_borrow_golden_field_reference_channel_silence_is_gap_not_false_record` | F-FLD | projected `Rvalue::Borrow` exists → none | `:6782` | (no projected borrow at all) | **A2** |
| 17 | `b23_oga07_strict_unification_field_borrow_is_reject` | F-FLD | `oga_07_count >= 1` → 0 | `:7513` | (no projected borrow at all) | **A2** |
| 18 | `contract_12_obligation_surface_is_explicit` | F-ID | OGA-PROV `Satisfied` → `Failed` | `:3758` | OGA-PROV (OGA-07 2b-i) | A1 |
| 19 | `double_free_clean_fixture_resolves_satisfied_after_closure` | F-ID | verdict `Accept` → `Reject` (collateral) | `:3999` | OGA-BORROW + OGA-07 | A1 |
| 20 | `e5_borrow_has_canonical_provenance` | F-ID | `mir.borrows.len() > 0` → 0 | `:3725` | direct carrier check | A1 |
| 21 | `e8_oga_07_diagnostic_carries_hierarchy_and_location` | F-ID (`borrow_fact_ids` cleared) | ≥1 OGA-07 diagnostic with `provenance: Some` → none | `:4335` | OGA-07 2b-ii (vacuous: no `BorrowData`) | A1 |
| 22 | `invalid_fact_id_hard_rejects_oga_07` | F-ID (`bd.fact = invalid`) | diagnostic "invalid (FactId … not in canonical table)" → absent | `:4048` | OGA-07 2b-ii (vacuous: no `BorrowData`) | A1 |
| 23 | `pristine_fixture_accept_is_fully_detector_verified` | F-ID | `report.provenance_verified` true → false | `:3894` | OGA-PROV (OGA-07 2b-i) | A1 |
| 24 | `run_pass_accept_maps_to_success_after_dblfree_closure` | F-ID | verdict `Accept` → `Reject` (collateral) | `:4173` | OGA-BORROW + OGA-07 | A1 |
| 25 | `stripped_provenance_hard_rejects_oga_07` | F-ID | precond `mir.iter().any(|f| !f.borrows.is_empty())` → false | `:4007` | precondition: no `BorrowData` | A1 |

**Totals: 23 × RC-A1, 2 × RC-A2.** Fixtures: 19 × F-ID, 4 × inline `&identifier`
(F-CMD/F-MULTI/F-UAM-MOVE), 2 × F-FLD.

### 5.1 Carrier-state verdict per fixture

For **all 19 F-ID + 4 inline** fixtures, the required carrier is:

| Carrier | Required? | State on arena path |
|---|---|---|
| `CanonicalBorrowTable.borrow_facts` (golden) | yes | **present** (recorded by `sema.analyze`) |
| `CanonicalBorrowTable.borrow_fact_ids` (index) | yes | **present** |
| Emitted `Rvalue::Borrow` instruction | yes | **present** (`arena_to_mir.rs:4950`) |
| `MirFunction.borrows[*]` `BorrowData` row | yes | **ABSENT** (never materialized) |
| `BorrowData.fact = Some(canonical FactId)` | yes | **ABSENT** (no row at all) |
| `FactId → BorrowFact` `ProvenanceChain` surfaced | for #21/#22 | **ABSENT** (2b-ii vacuous) |

For the **2 F-FLD** fixtures: the projected `Rvalue::Borrow` **and** its `BorrowData`
are both **ABSENT** — the construct lowered to `Constant::Int(0)`
(`arena_to_mir.rs:4962`) and the authority records no fact for a non-Identifier target
(`semantic_arena.rs:6853`).

**No stale or mislocated carrier was found in any of the 25.** The failure mode is
uniformly "carrier never materialized", not "carrier produced at the wrong location".
(Location-staleness — the "1B" class — is a default-path concern and is not the cause
here; see §9.)

---

## 6. Defect-class separation

### 6.1 Carrier defects (PROVEN)
* **RC-A1** — `BorrowData` never materialized on the arena path
  (`arena_to_mir.rs:4928-4966`; no `add_borrow` call). Accounts for 23/25.
* **RC-A2 (carrier aspect)** — projected `BorrowData` never materialized for `&x.field`
  (folds into the lowering gap below). Accounts for 2/25.

### 6.2 MIR-location defects
* **None proven** among the 25. The gate's exact-`(location, place, kind)` binding is
  not mis-satisfied here; there is simply no record to bind.
* **Observation (NOT a proven root cause):** the arena's borrow destination temp is
  typed with `self.number_type()` (`arena_to_mir.rs:4938`,
  `fresh_local_typed(mir, self.number_type())`), independent of the referent type.
  This did not produce any of the 25 failures (the gate's OGA-BORROW/OGA-07 checks do
  not consult the `dest` type), so it is recorded as an observation only.

### 6.3 Lowering gaps / semantic-policy questions
* **RC-A2 effective lowering gap** — `&x.field` → `Constant::Int(0)`
  (`arena_to_mir.rs:4962`); the `_` arm swallows the projected target. Whether
  projected borrows *must* be supported is a **policy question** (see §11), because
  the tests encode a projected-borrow contract that no path currently satisfies
  end-to-end (§9).
* The authority's deliberate non-recording of facts for non-Identifier targets
  (`semantic_arena.rs:6853`) is a **policy choice** that is *consistent* with providing
  no fact for projected borrows; the tests only require the *instruction + row*, not a
  golden fact, for that shape.

### 6.4 Unrelated failures
* **None.** Every one of the 25 traces to RC-A1 or RC-A2. Six tests (#5, #11, #13,
  #14, #19, #24) are *collateral*: their own subject assertions pass and only the
  final verdict — or OGA-PROV — flips. They are still caused by RC-A1.

---

## 7. Does the failure reproduce without MIR optimization?

**Yes — trivially, because no optimization runs in this path at all.**

* `arena_to_mir.rs` contains zero references to `optimize_mir*`, `optimize_mir_maintaining_records`,
  the pass manager, `borrow_check`, drop elaboration, or NLL (verified by token search).
* `golden_drive_ex` (`ownership_gate.rs:3632`) never invokes an optimizer or the pass
  manager; it calls `ArenaToMir::generate_mir` and returns.
* The gate is then invoked directly (`evaluate`) or via `run_gate_pass`
  (`ownership_gate.rs:3689`), which wraps the same gate in a `PassContext` with no
  transforms applied.

Therefore the 25 failures are **lowering/carrier failures that predate any optimizer
interaction**. `SHAHIN_NO_MIR_OPT` is irrelevant to them.

### 7.1 CLI-level reproducibility (observable)

Two minimal probes (written under `A:\opencode_tmp\arena_probe\`, outside the repo):

| Probe | Default path | `--arena` path |
|---|---|---|
| `borrow_id.sha` (F-ID) | **`GATE-REPORT verdict=Accept`** — `OGA-BORROW … 1 authentic borrowed end-point(s); 0 false-record(s); 0 false-promise(s)`; `OGA-PROV … Satisfied (2 borrow end-points cross-checked)` | **`[OWNERSHIP GATE] REJECT`** (raw MIR shows `Assign(2, borrow(Shared, 0))`, i.e. the instruction exists) |
| `borrow_field.sha` (F-FLD) | `[errorE40001] …` + exit 1 (no gate report) | `[errorE40001]`-class output + codegen reached (`[DEBUG] Monomorphization loop: 0 required_instantiations`) — no gate report |

Commands (reproducible; `cd` into the crate is required to avoid spurious `E20004`):

```
cmd /c "cd /d A:\wtd\wtd && \"<exe>\" A:\opencode_tmp\arena_probe\borrow_id.sha --dump-gate-report > out.txt 2>&1"
cmd /c "cd /d A:\wtd\wtd && \"<exe>\" A:\opencode_tmp\arena_probe\borrow_id.sha --arena --dump-gate-report > out.txt 2>&1"
```

`<exe>` was the current build at `A:\opencode_tmp\shahin_t2\debug\shahin.exe`.

**Significance:** the default path **Accepts** the identifier-borrow fixture with full
evidence; the arena path **false-Rejects** the *same program*. This is direct proof
that RC-A1 is an **arena-path evidence defect**, not a language-semantics rejection.

---

## 8. Existing regression coverage

* The 25 failing tests **are** the regression suite for the missing behaviour. They
  exist at `HEAD` (verified: `git show HEAD:wtd/src/ownership_gate.rs` contains all 25
  `fn`s) and the defect also exists at `HEAD` (0 `add_borrow` in
  `HEAD:wtd/src/arena_to_mir.rs`).
* The failing-name set is **byte-identical** to the pre-existing baseline captured
  before the recent WP-PMF work (`A:\opencode_tmp\t_wpc_close.log`): a
  `Compare-Object` of the 25 names returns **diff = 0**. The current run
  (`A:\opencode_tmp\arena_og_full.log`: `109 passed; 25 failed`) reproduces the same
  names.
* Therefore RC-A1/RC-A2 are **pre-existing at `df1efa2`** and not introduced by any
  uncommitted change in this working tree.
* The **default production path is covered by other, passing** tests
  (`wppmf_*`, `b1_uam_*`, `wpc_*`, `wpbplus_*`, `wphpp_*` batteries). The arena path is
  covered **only** by these 25 (currently red) fixtures.

---

## 9. Insufficient evidence / unproven hypotheses

Labelled **INSUFFICIENT EVIDENCE** — explicitly NOT used as proof anywhere above.

1. **Exact emitter of `E40001`.** The F-FLD source emits `[errorE40001] <msg>`
  (two `mir::Location`s) on **both** the default and `--arena` CLI paths. The renderer
  is `diagnostic_renderer.rs:122-127` (`"[{severity}{code}] {message}"`); the `E4`
  prefix is the MIR/SSA/Optimization category (`diagnostic.rs:131-133`); the only
  declared `mir(1)` code is `MIR_INVALID_BLOCK` (`diagnostic.rs:469`), but **no emitter
  of that constant (or an inline `ErrorCode::mir(1)`) was located in `src`** (excluding
  the bundled `src/rust-1.94.1/` compiler tree). **INSUFFICIENT EVIDENCE** for the exact
  emitter and therefore for whether `&x.field` is rejected by design or by a separate
  defect. Recorded as an open question (§11), not as a root cause.

   > UPDATE (RESOLVED, U-4): the emitter is `src/nll.rs:1110-1113`, the drop-while-borrowed check. For the projected borrow `&x.field` the NLL analyzer yields no `borrow_end` (treated as live to end-of-function), so `x` (local 0) is dropped while the borrow is still alive. The message is surfaced as `E40001` because it travels through `ast_to_mir::emit_diagnostic` (`src/ast_to_mir.rs:305-315`), which hard-codes `ErrorCode::mir(1)` = `MIR_INVALID_BLOCK`; the NLL error itself carries no error code. `--arena` does not emit this (it lowers `&x.field` to `Constant::Int(0)` and reaches codegen). The two `mir::Location`s are the borrow location and the drop location of the NLL check, not a `MIR_INVALID_BLOCK` site. This is a borrow-liveness rejection, not a move error.
* Consequence: RC-A2's classification as "lowering gap" is proven (the `_` arm at
  `arena_to_mir.rs:4962` returns `Constant::Int(0)`); whether the *language* should
  support `&x.field` is **not** decided here.
* A separate, unproven hypothesis was **not** used: that the projected-borrow tests are
  "aspirational". They may be; that is exactly the owner decision in §11.

* Also **not** investigated in this package (out of scope): arena drop-schedule carrier
  completeness; arena move-carrier completeness (the F-ID fixtures have no moves, and
  the inline fixtures do; their move-side evidence was not adjudicated here because the
  failing assertions are all borrow/provenance assertions).

---

## 10. Ranked remediation proposal (proposal only - NOT implemented)

Ranked by (evidence strength × number of fixtures unblocked × risk).

### R-1 — Materialize `BorrowData` for arena `&identifier` (fixes 23/25)

* **Change site:** `arena_to_mir.rs:4928-4966`, `Node::Identifier` arm — after
  `b.push_instruction(... Rvalue::Borrow ...)` at `:4950`, append one
  `MirFunction.borrows.push(BorrowData { … })` (or call a `mir.add_borrow`-style helper)
  with:
  * `place = borrow_place` (the place that was borrowed),
  * `kind` (the same `BorrowKind` used in the instruction),
  * `location = Location { block, statement: <index of the pushed instruction> }`,
  * `fact = semantic.borrow_fact_for_node(expr_id)` (`semantic_arena.rs:3516`;
    `expr_id: NodeId` is already in scope — `arena_to_mir.rs:4672`).
* **Reference implementation to mirror:** default-path `ast_to_mir::register_borrow`
  (`ast_to_mir.rs:365`) and its call sites.
* **Acceptance criteria:**
  1. `cargo test --lib ownership_gate` → the 23 RC-A1 fixtures pass; the 2 RC-A2
     fixtures still fail (expected until R-2).
  2. The 2 pre-existing `lexer_audit` failures and
     `arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl` are **not**
     affected (they stay failing — pre-existing, out of scope).
  3. Full-lib failure set shrinks by exactly 23 names, no new failures.
  4. Corpus A/B flip count `flips=0` on the default path (this change is arena-only,
     opt-in; the default path must be byte-identical).
  4b. CLI: `--arena` on `borrow_id.sha` no longer false-Rejects (or, if it still does,
     the residual diagnostic must be traceable to a *different* obligation).
* **Risk:** low for the default path (arena is opt-in and `arena_to_mir.rs` is only
  reached via `--arena` and the gate tests). Medium within the arena path (needs the
  right `statement` index and `place`).

### R-2 — Decide + implement projected-borrow lowering for arena `&x.field` (2/25) — BLOCKED ON OWNER DECISION

* **Change site:** `arena_to_mir.rs:4962` (`_ =>` arm) — add a target arm that lowers
  the projected `Place` and emits a projected `Rvalue::Borrow` (+ supplied `BorrowData`).
* **Acceptance criteria:** the 2 F-FLD fixtures align with the owner's decision; if the
  decision is "not supported", the tests themselves must be re-scoped to assert the
  documented rejection — a **spec/test** decision the owner must make (this package does
  not).
* **Blocker:** the §9 E40001 **INSUFFICIENT EVIDENCE** item, and the owner decision in
  §11.

### R-3 — (Coverage/guard) do not regress the default path

* **Change site:** none (policy). Acceptance: the corpus A/B flip count stays 0 and the
  default-path witness sweep is unchanged.

**Explicitly NOT proposed here:** any change to `Accept`/`Reject`/`Unavailable`
semantics, the `Unavailable` cap, verdict precedence, or gate obligation/diagnostic
formats. R-1/R-2 produce *evidence*; they do not change the gate's grading rules.

---

## 11. Unresolved owner decisions (this package does NOT choose)

1. **U-1 (RC-A2 semantics).** Must the Arena path (and the language) support projected
   borrows `&x.field`? The 2 F-FLD tests encode "yes, lowered to a projected
   `Rvalue::Borrow` + projected `BorrowData`". The current arena path lowers it to
   `Constant::Int(0)` (`arena_to_mir.rs:4962`), and the CLI (both paths) emits `E40001`
   on the same source. **Owner must decide**: implement projected borrows, or re-scope
   the 2 tests to assert the documented rejection.
2. **U-2 (arena as production).** `--arena` is opt-in today and the default path is
   correct for F-ID. **Owner must decide** whether the arena path is intended to become
   a shipping path (which would make RC-A1/A2 release-blocking) or remains an
   experimental harness. This changes the priority of R-1/R-2 but not their validity.
3. **U-3 (test-scope coupling).** 5 tests (#5, #11, #13, #14, #19, #24) use an unrelated
   subject (UAM/NLL/DBLFREE/run_pass) but assert the *final verdict* on an
   indirectly-coupled multi-obligation result. **Owner must decide** whether those
   collateral assertions are intended to be coupled (they currently are). This package
   does not change them.
4. **U-4 (E40001 origin).** The exact emitter of `E40001` on `&x.field` was not located
   (**INSUFFICIENT EVIDENCE**, §9). **Owner may want** this pinned before R-2, since it
   may reveal a separate defect.
5. **U-5 (borrow `dest` type).** The arena types the borrow `dest` temp as
   `self.number_type()` (`arena_to_mir.rs:4938`). Not a proven cause of any of the 25.
   **Owner/next WP decides** whether this is a latent type-location defect worth a fix.

> UPDATE (ratified): Owner decided **U-2(a)** — `--arena` remains an **experimental harness**. The 25 arena failures are expected; R-1/R-2 are not authorized. U-4 is **resolved**: E40001 on `&x.field` (default path) comes from `src/nll.rs:1110-1113` (drop-while-borrowed), surfaced as E40001 because `ast_to_mir::emit_diagnostic` hard-codes `ErrorCode::mir(1)`. U-1,U-3,U-5 deferred. WP-ARENA U-1..U-5 closed in disposition with no code changes.

**Carried-over decisions from prior packages (not re-opened here):** F-PMF3
partial-move-out read semantics; WP-D.2 healthy partial-move verdict cells (now
DONE - `tests/cli_partial_move_verdict_cells.rs`); WP-I I5 (now CLOSED - owner
ruling D-1: contract amended, `--force` never overrides the gate);
WP-C R-C1 (now CLOSED - owner D-2 acknowledged); WP-B+ O-B+1/O-B+2 (now CLOSED -
owner D-3/D-4); C1-1 formal closure (now CLOSED — owner-ratified 2026-10-17).

---

## 12. Non-claims and closure of this work package

* This document does **not** claim the Arena path is correct; it claims the opposite is
  **proven** for the evidence carriers: `BorrowData` is never materialized for
  `&identifier`, and `&x.field` is not lowered at all.
* This document does **not** infer that "passing fixtures imply correctness"; it
  individually accounts for 25/25 and shows the *same* two root causes.
* This document does **not** treat the E40001 observation as proof (§9).
* No source, test, spec, registry, or fixture file was modified by this package; the
  only file written is this report. No generated files, build scripts, or formatting
  were touched. No Git mutation was performed.
* **Per the work-package instruction, execution stops here.** Remediation (R-1/R-2) is
  **not** started in this package.

### Reproduction index (all artefacts under `A:\opencode_tmp\`, outside the repo)

| Artefact | Contents |
|---|---|
| `arena_og_full.log` | full `cargo test --lib ownership_gate` output (109 passed / 25 failed) |
| `arena_failures.txt` | the 25 panic messages + assertion text (extracted) |
| `og_mapping.txt` | per-test `golden_drive(<fixture>)` mapping |
| `og_fixtures.txt` | UTF-8 dump of all fixture consts + inline fixtures |
| `t_wpc_close.log` | pre-existing baseline failure-name set (identical to current) |
| `arena_probe/borrow_id.sha`, `arena_probe/borrow_field.sha` | CLI probes (F-ID, F-FLD) |
| `arena_probe/*_default.log`, `arena_probe/*_arena.log` | default vs arena CLI outputs |

**Headline:** 25/25 accounted for; **23 proven RC-A1** (missing `BorrowData` on the
arena path, `arena_to_mir.rs:4928-4966`/`:4950`), **2 proven RC-A2** (`&x.field`
lowered to `Constant::Int(0)`, `arena_to_mir.rs:4962`); both pre-existing at
`df1efa2`; both reproduce without any MIR optimization; neither is an unrelated
failure.
