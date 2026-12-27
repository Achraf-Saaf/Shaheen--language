# AO-MIR-RECORD-LOCATION-SYNC-1B — C1-1 Review Response 01

**Scope:** the mandatory pre-closure review point raised on C1-1 (CFG hardening in
`src/mir.rs`).
**Status:** verdict **conditionally holds** — the invariant is *proven* for all
valid inputs and all sound transformation stages; one **fault-injection hook**
(debug-only when written; compiled in release since 2026-12-27) did reach the
assert and has been repaired. One supporting change lands in
`src/main.rs` (outside the named target file) and is flagged for authorization.
**Baseline:** `df1efa2` · branch `milestone/i9.3` · tree UNCOMMITTED · no git
mutations performed.

---

## 0. The review point (verbatim intent)

Using `assert!` in a public CFG interface turns an invalid id into a panic. That
removes the silent degradation, but does **not by itself** prove that crashing is
the right failure policy for every caller — especially if the MIR is untrusted or
could be unsound due to a prior stage. Required verification:

1. **R1** — every CFG-construction path guarantees the invariant *before* use.
2. **R2** — no valid input and no expected-sound transformation stage can reach
   the assertions with illegal ids.
3. **R3** — the panic policy is compatible with the compiler contract, *or* there
   is a documented architectural justification.

The `mir_to_ir.rs:2212` panic is to be logged as an independent matter (it must
not block C1-1 once independence is established).

**Verdict summary:** **R1 ✅ proven** · **R2 ✅ proven for valid inputs/sound
stages; ✗ one fault-injection hook (debug-only then, repaired)** · **R3 ✅ justified**
(same ICE policy already used in `mir.rs`). `mir_to_ir.rs:2212` is independent.

---

## 1. Exactly what C1-1 changed (the surface under audit)

Four edits, `src/mir.rs` only:

| Site | Old behaviour | New behaviour |
|---|---|---|
| `ControlFlowGraph::add_edge` | silently dropped an edge whose endpoint was out of range | `assert!`s both endpoints in range |
| `ControlFlowGraph::successors` | returned `&[]` for an out-of-range id (read as a *valid sink*) | `assert!`s in range, then indexes |
| `ControlFlowGraph::predecessors` | same as above | `assert!`s in range, then indexes |
| `MirFunction::build_cfg` | assumed `blocks[i].id == i` silently | `assert!`s `blocks[i].id == i` at the boundary |

No signature changed; no `Accept`/`Reject`/`Unavailable` semantics changed.

---

## 2. R1 — every CFG-construction path guarantees the invariant

### 2.1 Inventory of every `blocks` mutation site (exhaustive)

Searched: `.blocks.retain / .remove / .pop / .swap_remove / .drain / .truncate /
.sort / .insert / .clear / .extend / .append / .blocks =` across `src/**/*.rs`.

| # | Site | Kind | Densified before next CFG use? |
|---|---|---|---|
| 1 | `mir_canonicalize.rs:81-89` `remove_empty_blocks` | remove | ✅ `renumber_blocks` @89 |
| 2 | `mir_canonicalize.rs:126` `merge_linear_blocks` | remove | ✅ `renumber_blocks` @171 |
| 3 | `mir_canonicalize.rs:167-171` `merge_linear_blocks` | drain+assign | ✅ `renumber_blocks` @171 |
| 4 | `mir_optimize.rs:87` DCE Phase-1 `retain` | remove | ✅ `pass_manager/mod.rs:116` `renumber_blocks` |
| 5 | `ast_to_mir.rs:6848` `optimize_mir` (DCE inside) | remove | ✅ `renumber_blocks` @6870 |
| 6 | `certification.rs:155` `normalize_mir` | rebuild | ✅ sets `b.id = new_id` (canonical *by construction*) |
| 7 | `main.rs:2709` whole-block injection | remove | ✅ **test-only hook** (debug-only then; release too since 2026-12-27), now `renumber_blocks` @2729 (see §4) |
| 8-11 | `mir.rs:1943`, `mir_optimize.rs:3467`, `ownership_gate.rs:5950/6460`, `pass_manager/pipeline.rs:216/234/273/292` | reassign | 🅣 test-only |

**Block *additions*** (must also preserve the invariant):
- `MirFunction::add_block` (`mir.rs:861`) mints `id = self.blocks.len()` then
  pushes → invariant preserved by construction.
- `inline_small_functions` (`mir_optimize.rs:1596`, `blocks.extend(inlined)`) **does
  violate** the invariant (callee ids shifted by `block_offset`, `param_block`
  pushed first) — but it is called **only from `#[cfg(test)]`** (`mir_optimize.rs`
  lines 3515/3566/3614/3642/3688), never from `optimize_mir` or the pipeline.
  Not reachable in a shipped build.
- No site *reorders* blocks (`sort` unused).
- `certification.rs:normalize_mir` explicitly renumbers to sequential ids → it
  *establishes* the invariant rather than threatening it.

### 2.2 The pipeline guarantee

Registered full pipeline (`pass_manager/mod.rs:267-279`):

```
canonicalize → mir-validate → constant-fold → dce → copy-propagation
             → gvn → licm → mir-validate → mir-to-ir
```

- **`canonicalize`** (first pass, no deps) runs `remove_empty_blocks` +
  `merge_linear_blocks` to fixpoint; both renumber. Output is canonical.
- **`dce`** removes blocks, then the pass wrapper calls `renumber_blocks`
  (`mod.rs:116`). Output is canonical.
- **`constant-fold`, `copy-propagation`, `gvn`, `licm`, `mir-validate`,
  `mir-to-ir`** do **not** mutate `blocks` at all (proven by the exhaustive
  mutation search in 2.1; `mir-to-ir` is a no-op marker `mod.rs:179-185`).
- **Lowering** (`ast_to_mir.rs`) calls `optimize_mir` then `renumber_blocks`
  (`6870`).

⇒ After lowering, after `canonicalize`, and after `dce`, coordinates are canonical;
no later pass disturbs them. **Therefore the shipping MIR is canonical at the
gate and at every analysis that consumes it.**

The `AnalysisKind::Cfg` analysis and `licm` use a **different** CFG type,
`crate::mir_cfg::MirCfg` (`manager.rs:164`, `mod.rs:230`), which is **id-keyed**
(`HashMap<BlockId, …>`, e.g. `succs.get(&b)`), so it does not carry the positional
`id == index` assumption and cannot trip these asserts. `MirCfg` is out of the
C1-1 scope (which names `ControlFlowGraph`/`build_cfg`).

### 2.3 Every production `build_cfg()` caller

Boundary of each file's `#[cfg(test)]` module used to classify:

| Caller | Line | Test-module starts | Class |
|---|---|---|---|
| `borrow_check.rs` | 900, 921, 1747, 1811 | 2491 | production |
| `dataflow.rs` (`GateStateSnapshot::from_mir`) | 804 | 846 | production |
| `detector_nll.rs` (`analyze_nll`) | 392 | 497 | production |
| `drop_elaboration.rs` | 331 | 920 | production |
| `liveness_advanced.rs` | 106 | 320 | production |
| `nll.rs` | 818, 955, 1115, 1413, 1494, 1782 | 1834 | production |
| `ownership_gate.rs` | 930 | 3592 | production |
| `polonius.rs` | 805, 1114 | 1652 | production |
| `main.rs` (test injection) | 2690 | — | test-only (debug-only then; release too since 2026-12-27) |
| `mir.rs`, `nll.rs` tests, `dataflow.rs` tests | — | — | test |

Every **production** caller consumes the shipping MIR (canonical per §2.2), so the
boundary check and the traversal asserts hold. R1 **satisfied**.

---

## 3. R2 — can a *valid input* or *sound stage* reach the asserts?

### 3.1 There is no untrusted MIR

`MirFunction` is **not** `Deserialize`; there is no `serde_json::from_str::<MirFunction>`
anywhere in the tree. MIR is only ever produced by the compiler's own
lowering/passes. The only untrusted artefact is `.sha` **source**, which never
encodes block ids. So the "untrusted MIR" branch of the review point is **empty**.

### 3.2 Traversal callers are in range under canonical coords

All `successors` / `predecessors` callers derive their argument from either
(a) enumeration of `func.blocks` (so `b.id`, which equals the index under the
invariant) or (b) a prior in-range `successors`/`predecessors` result
(e.g. `nll.rs` `successors`→`predecessors` chains). Under canonical coords these
are always in range. The one caller that could historically pass an arbitrary id —
`detector_nll::reachable_blocks` — already guards `b >= reachable.len()` before
calling `cfg.successors(b)`.

### 3.3 Verdict for R2

- **Valid inputs / sound stages:** the asserts are **unreachable** (R1 + §3.1/3.2).
- **Deliberate unsoundness:** one case exists — the fault-injection hook
  (debug-only when written; compiled in release since 2026-12-27). See §4. It is neither a valid input nor a sound stage, but it *did*
  reach the assert and broke the B1 non-vacuity CLI test; it has been repaired.

---

## 4. The one real reachability — test fault injection (debug-only when written; release since 2026-12-27) (and its repair)

### 4.1 Finding

`main.rs` `inject_drop_loss_for_test` (compiled in all profiles since 2026-12-27;
was debug-only when written; inert unless `SHAHIN_INJECT_DROP_LOSS=whole-block`) removes a Drop-bearing block to simulate a
silent loss, then the ownership gate runs (`main.rs:2410` → gate at `2412`).

The original hook removed the block **without** splicing the edges that pointed to
it and **without** renumbering. Pre-C1-1 the dangling edge was silently absorbed by
`add_edge`; post-C1-1 it trips the `add_edge` assert
(`src/mir.rs:1293`) — reproduced end-to-end:

```
test cli_whole_block_drop_loss_is_unavailable_and_reported ... FAILED
thread 'shahin-cli' panicked at src\mir.rs:1293:9:
    ControlFlowGraph::add_edge: target block id 3 out of range (num_blocks = 3)
```

Root cause note: no non-entry block in a *connected* CFG has empty predecessors,
so the "prefer a CFG-safe (unreachable) target" preference never matches and a
dangling predecessor edge is essentially always left. The old silent drop was
therefore **load-bearing** for this debug harness.

### 4.2 Repair (in `main.rs`, test-only hook)

After removing the block, splice its predecessors out (`terminator = Unreachable`)
using the predecessors captured from the canonical pre-removal CFG, then
`renumber_blocks`:

```rust
let preds = f.build_cfg().predecessors(f.blocks[idx].id).to_vec();
let removed = f.blocks.remove(idx);
for p in preds {
    if let Some(pb) = f.blocks.iter_mut().find(|b| b.id == p) {
        pb.terminator = mir::Terminator::Unreachable;
    }
}
crate::mir_canonicalize::renumber_blocks(f);
```

Why the non-vacuity intent is preserved: the gate's drop-evidence 1:1 audit
(`ownership_gate.rs:2766+`) matches committed `MirDropRecord`s against *emitted*
Drops by **identity + place**, not by coordinate. The vanished block's record is
orphaned by `renumber_blocks` and its Drop is gone, so the audit still fires
`OGA-DROP-RECORD-GAP` → `verdict=Unavailable`, exactly as before.

### 4.3 Result

```
test cli_intra_block_drop_loss_is_unavailable_and_reported ...... ok
test cli_whole_block_drop_loss_is_unavailable_and_reported ...... ok
test result: ok. 2 passed; 0 failed
```

### 4.4 Scope flag

This repair lands in `src/main.rs`, **outside the named target file
`src/mir.rs`**. It is a *necessary* consequence of the authorized hard assert: an
assert required by the owner makes the previously-tolerated ill-formed injection
state fatal, so the debug hook must itself maintain the now-enforced invariant. It
changes **no** public interface and **no** gate verdict semantics; it is
env-gated (and debug-gated when written; now compiled in release too). **Requesting the owner's
acknowledgment** of this single out-of-target supporting change (or an alternative
directive).

---

## 5. R3 — panic policy justified

- **Precedent, same file/module:** `mir.rs:871` already does
  `panic!("[ICE-024] INV-M1 violated: Block {} not found in function {:?}", …)`,
  and `mir.rs:944` uses `debug_assert!`. Panicking on a violated MIR **structural**
  invariant is the established convention here (ICE = Internal Compiler Error).
- **Correctness direction:** a malformed CFG is a compiler bug, not user error. A
  loud, fail-closed ICE is strictly safer than a silently wrong analysis result
  (the previous `OOR → &[]` behaviour could read an invalid block as a *valid
  sink*, i.e. a false "no successors").
- **Reachability:** unreachable for all compiler-generated MIR (§3); reachable
  only by deliberate corruption (§4), which is now repaired to keep the MIR
  well-formed. A future regression that breaks densification surfaces as an
  explicit ICE at the construction boundary instead of a silent wrong CFG.
- Signatures unchanged; in both debug and release (`assert!`, not
  `debug_assert!`), matching the request to keep the check live.

---

## 6. Independent matter — `mir_to_ir.rs:2212`

`tests/features/test_auto_deref.sha` panics at `src/mir_to_ir.rs:2212`
(`M1-ABI-AUTHORITY: no canonical return type recorded for function …`). Established
independence:

- it is in LLVM-IR lowering, **after** the gate report;
- present identically **with and without** C1-1 (verdict `Accept` both);
- at `df1efa2` the file is `Reject`ed *before* codegen.

Out of C1-1 scope; logged as a separate issue.

---

## 7. Tests added for this review point

Ten new `mir.rs` tests (eight from the original C1-1, two added here):

| Test | Purpose |
|---|---|
| `test_cfg_add_edge_from_out_of_range_panics` | invalid *source* edge endpoint ⇒ panic |
| `test_cfg_add_edge_to_out_of_range_panics` | invalid *target* edge endpoint ⇒ panic |
| `test_cfg_successors_out_of_range_panics` | OOR `successors` ⇒ panic (no silent sink) |
| `test_cfg_predecessors_out_of_range_panics` | OOR `predecessors` ⇒ panic |
| `test_build_cfg_rejects_noncanonical_ids` | `blocks[i].id != i` ⇒ panic at boundary |
| `test_cfg_add_edge_valid_is_stored` | valid edge stored |
| `test_cfg_in_range_empty_is_a_valid_sink` | in-range leaf = valid empty sink |
| `test_build_cfg_accepts_canonical_ids` | valid canonical CFG builds |
| `test_build_cfg_after_renumber_block_is_canonical` | **R1**: gap → `renumber_blocks` → `build_cfg` OK + retargeted edge correct |
| `test_canonicalize_preserves_canonical_ids` | **R1**: `canonicalize` output satisfies `blocks[i].id == i` and builds |

The last two encode the *guarantee* (not just the failure mode): they would panic
if densification regressed.

---

## 8. Evidence

| Check | Result |
|---|---|
| `cargo test --lib` | **1712 passed / 29 failed / 7 ignored** (1702 + 10 new tests; the 29 are the pre-existing `ownership_gate`×25, `lexer_audit`×2, `arena_to_mir`×1, `compiler_lexer`×1 — **zero new**) |
| `cargo test --test cli_drop_loss_injection` | **2 passed / 0 failed** |
| Corpus sweep (271 files), current vs C1-1 binary | **same=271 diffs=0** |
| Witnesses (25) | **ok=25 diffs=0 panics=0** |
| Asserts fired on corpus | **0** (except the intentional debug injection, repaired) |
| `src/mir.rs` line endings | CRLF, bare LF = 0 |
| `src/main.rs` line endings | UTF-8 BOM, CRLF, bare LF = 0 |
| `git diff --check` | exit 0 |

**Pre-existing, unrelated:** `cargo test` (all targets) cannot complete because two
integration targets reference a non-existent `shahin::ast::LetStatement`
(`ownership_gate_real_traversal_tests`, `ownership_provable_move_arena_test`); this
symbol is absent at HEAD too, and neither file is modified. `--lib` (the standing
reference) and targeted `--test` runs are unaffected.

---

## 9. Conclusion & asks

- **R1, R2 (valid/sound), R3:** satisfied and documented.
- **R2 exception:** the test-only whole-block injection (debug-only when written;
  release since 2026-12-27) reached the assert and
  **broke a stack test**; repaired in `src/main.rs` with a minimal,
  intent-preserving splice + densify. **Flagged as an out-of-target supporting
  change — awaiting acknowledgment.**
- C1-1 is otherwise complete; closure remains pending the owner's review, per the
  approved sequence (capture the position before requesting more scope — no
  further scope requested).
