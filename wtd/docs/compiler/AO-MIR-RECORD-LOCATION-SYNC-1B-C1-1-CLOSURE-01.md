# AO-MIR-RECORD-LOCATION-SYNC-1B — C1-1 (CFG HARDENING) CLOSURE 01

Status: **IMPLEMENTED — RATIFIED / CLOSED (owner, 2026-10-17).** (Owner order: "C1-1 — تشديد CFG", named target file `src/mir.rs`; the owner ratified the single supporting change outside it — the `src/main.rs` test hook (debug-only when written; compiled in all profiles since 2026-12-27) — see ADDENDUM 01 §A.1 and REVIEW-RESPONSE 01 §4.4.)
Git: **prohibited** — all work uncommitted. Scope: `src/mir.rs` (the four assertions plus the
test module) **and** one owner-ratified test-only supporting change in `src/main.rs` (debug-only when written; compiled in release since 2026-12-27) (the
fault-injection hook — ADDENDUM 01 §A.1).
`detector_nll.rs`, move records, and constant-fold were **not** edited; no C1-4/C1-6/C2 work.

---

## 1. Objective

Remove the two silent-degradation behaviours in the CFG and verify the canonical
coordinate invariant at the CFG-construction boundary:

1. `ControlFlowGraph::add_edge` **silently dropped** any edge whose endpoint was out of
   range — hiding a structural error.
2. `ControlFlowGraph::successors` / `predecessors` **silently returned `&[]`** for an
   out-of-range id — making an invalid id indistinguishable from a real sink block.
3. `MirFunction::build_cfg` did not verify that `blocks[i].id == i`.

---

## 2. Changes (all in `src/mir.rs`)

### 2.1 `add_edge` — no silent drop (explicit assertion)
Before:
```rust
pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
    if from < self.successors.len() && to < self.predecessors.len() {
        self.successors[from].push(to);
        self.predecessors[to].push(from);
    }
}
```
After (signature unchanged; explicit failure):
```rust
pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
    assert!(from < self.successors.len(),
        "ControlFlowGraph::add_edge: source block id {from} out of range \
         (num_blocks = {}); refusing to silently drop the edge", self.successors.len());
    assert!(to < self.predecessors.len(),
        "ControlFlowGraph::add_edge: target block id {to} out of range \
         (num_blocks = {}); refusing to silently drop the edge", self.predecessors.len());
    self.successors[from].push(to);
    self.predecessors[to].push(from);
}
```

### 2.2 `successors` / `predecessors` — OOR is an error, not an empty sink
Before:
```rust
pub fn successors(&self, block: BlockId) -> &[BlockId] {
    self.successors.get(block).map(|s| s.as_slice()).unwrap_or(&[])
}
```
After (signature unchanged; explicit failure):
```rust
pub fn successors(&self, block: BlockId) -> &[BlockId] {
    assert!(block < self.successors.len(),
        "ControlFlowGraph::successors: block id {block} out of range \
         (num_blocks = {}); refusing to report an invalid id as a block", self.successors.len());
    &self.successors[block]
}
```
`predecessors` is the mirror image.

### 2.3 `build_cfg` — boundary invariant check
```rust
pub fn build_cfg(&self) -> ControlFlowGraph {
    for (i, block) in self.blocks.iter().enumerate() {
        assert!(block.id == i,
            "MirFunction::build_cfg: invariant `blocks[i].id == i` violated \
             at index {i} (block id = {}); the block coordinates are not \
             canonical, so the CFG would address the wrong slots", block.id);
    }
    let mut cfg = ControlFlowGraph::new(self.blocks.len());
    /* ... edges unchanged ... */
}
```

### 2.4 Choice of failure mechanism
Public signatures are **unchanged** (`()` and `&[BlockId]`); the mechanism is an
assertion (`assert!`), which is explicit in **both** debug and release (no silent drop
in either). Justification / necessity: the only way to satisfy "no silent drop" and
"OOR ≠ empty sink" **without** changing the public interface was an in-place assertion.
The evidence in §4 shows this is compatible with every current caller.

---

## 3. Tests added (`src/mir.rs`, test module — 8 new)

| test | proves |
|------|--------|
| `test_cfg_add_edge_valid_is_stored` | valid edge stored; valid behaviour unchanged |
| `test_cfg_in_range_empty_is_a_valid_sink` | in-range id with no edges is still `&[]` |
| `test_cfg_add_edge_from_out_of_range_panics` | OOR source → explicit failure (`#[should_panic]`) |
| `test_cfg_add_edge_to_out_of_range_panics` | OOR target → explicit failure (`#[should_panic]`) |
| `test_cfg_successors_out_of_range_panics` | OOR id is **not** reported as a sink (`#[should_panic]`) |
| `test_cfg_predecessors_out_of_range_panics` | same for predecessors (`#[should_panic]`) |
| `test_build_cfg_accepts_canonical_ids` | canonical function builds expected edges |
| `test_build_cfg_rejects_noncanonical_ids` | `blocks[i].id != i` → explicit failure (`#[should_panic]`) |

---

## 4. Evidence

### 4.1 Targeted tests
`cargo test --lib cfg` → **25 passed / 0 failed** (all 8 new + existing `test_cfg_basic`).

### 4.2 Reference suite (pre-existing vs new failures separated)
| build | passed | failed | ignored |
|-------|--------|--------|---------|
| before C1-1 (Design-C only) | 1702 | 29 | 7 |
| **after C1-1** | **1710** | **29** | **7** |

- `+8` passed = exactly the 8 new tests.
- **29 failed = identical to baseline**; every failure is in a known pre-existing module
  (`ownership_gate::tests::*` golden-fact, `lexer_audit::*`, `arena_to_mir::tests::*`).
- The filter "failures NOT in the pre-existing modules" returned **empty**.
- No new panic in `mir::tests` or in any CFG path.

⇒ **No existing caller relied on the silent drop / OOR-`&[]` behaviour.**

### 4.3 Corpus A/B (gate-level regression)
Design-C binary vs C1-1 binary, 271 `reached=True` files: **0 verdict differences**
(`Accept=262`, `Reject=9` in both). The new assertions fired on **0** files — i.e. the
Design-C coordinate invariant holds across the whole corpus, so no structural violation
is being hidden.

### 4.4 Witness suite (25 probes)
Verdicts identical to Design-C: A1/U1–U3/C1–C3/D1–D4 Reject, D5/D7 Accept, D6 Reject,
E1–E3 Reject, V3/V4 Reject, V5 Accept, T1/T2/T4/T7 Reject, T6 Accept. No panics.

### 4.5 One panic observed — pre-existing, unrelated
`tests/features/test_auto_deref.sha` panics at **`src/mir_to_ir.rs:2212`**
("M1-ABI-AUTHORITY: no canonical return type recorded …"), i.e. during LLVM-IR lowering,
**after** the gate report. It is **not** a CFG assertion (a fired CFG assert would panic
in `mir.rs` and *before* codegen). It is reached only because the gate now *accepts* this
file (an earlier Stage A/B/C improvement); `df1efa2` stopped at `REJECT` and never reached
codegen. It is present identically with and without C1-1 (`designC` recorded the same
`Accept`), so it is **pre-existing and out of C1-1 scope**.

### 4.6 Hygiene
- `mir.rs`: CRLF=2190, bare LF=0.
- `git diff --check`: exit 0.
- No `git add/commit/reset/stash`.

---

## 5. Acceptance criteria — mapping

| criterion | status |
|-----------|--------|
| no silent drop of an invalid edge | ✅ `add_edge` asserts |
| OOR id not treated as a valid sink | ✅ `successors`/`predecessors` assert |
| new tests prove explicit failure (invalid) and unchanged behaviour (valid) | ✅ 8 tests (§3) |
| targeted tests pass; reference results recorded; pre-existing failures separated | ✅ §4.1–4.2 |
| closure report: files, diffs, tests, remaining constraints | ✅ this document |

---

## 6. Remaining constraints / open items (out of this order's scope)

1. `src/mir_to_ir.rs:2212` — pre-existing codegen panic (missing canonical return type).
   Not CFG; not in scope. Flagged for a future order.
2. **C1-4 (statement half)** — instruction-removing passes other than DCE
   (`constant-fold`, and any instruction removal inside `optimize_mir`) do not yet report
   index shifts for records.
3. **C1-6** — move preservation across constant folding.
4. **C2** — bounded identity-based `MirMoveRecord` retirement.
5. Design C final closure remains conditional on review (per owner decision).

No additional scope is requested in this document.

---

## 7. Files touched

- `src/mir.rs` — `ControlFlowGraph::add_edge`, `ControlFlowGraph::successors`,
  `ControlFlowGraph::predecessors`, `MirFunction::build_cfg`, and the test module.

Rollback: revert the four hunks (§2.1–2.3 and the tests §3) only.
