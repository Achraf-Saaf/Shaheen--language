# AO-MIR-RECORD-LOCATION-SYNC-1B — C1-1 CLOSURE 01 · ADDENDUM 01

Addendum to `AO-MIR-RECORD-LOCATION-SYNC-1B-C1-1-CLOSURE-01.md`. It records (a) the
**one supporting change outside `src/mir.rs`** that C1-1 required, (b) two further tests,
(c) refreshed evidence, and (d) the C1-4 disposition. Nothing here changes the public
interfaces or the gate's verdict semantics. **Ask (§A.5): owner acknowledgment to close C1-1.**

---

## A.1 Supporting change outside `src/mir.rs` — `src/main.rs` (fault-injection hook)

**Why it belongs to C1-1 (necessity).** C1-1 makes the CFG construction boundary strict:
`build_cfg` now asserts `blocks[i].id == i`, and `ControlFlowGraph::add_edge` asserts both
endpoints are in range. The **test-only** fault-injection hook
`inject_drop_loss_for_test` (debug-only when written; compiled in release since 2026-12-27) (`src/main.rs`) has a whole-block removal arm that removed a
block **without** splicing its predecessors' successors nor reindexing. After C1-1 that
left a stale edge target, and the gate's `build_cfg` correctly **panicked**
(`src/mir.rs`: `add_edge: target block id 3 out of range`). The hook — not the C1-1
invariant — was wrong: it produced non-canonical MIR. Fixing the hook is therefore a
**necessary consequence of enforcing the invariant**, not a scope expansion.

**Change.** After removing the target block, splice it out of the CFG:
capture `preds = f.build_cfg().predecessors(f.blocks[idx].id).to_vec()`, set each
predecessor's terminator to `mir::Terminator::Unreachable`, then `renumber_blocks(f)`.
Result: the injected (broken) MIR is itself canonical, so the injection still exercises
the *gate* rather than tripping the new *assertion*.

**Blast radius.** Gated by an explicit env var (`SHAHIN_INJECT_DROP_LOSS`); was
compiled for debug only when written, and since 2026-12-27 compiles in release too
(still inert unless the env var is set); does not touch any public interface, `Accept`/`Reject`/`Unavailable`
semantics, the `Unavailable` cap, verdict precedence, or gate obligation/diagnostic formats.

**Verification.**
- markers present after edit: `preds-loop=1`, `unrea=1`; `main.rs` BOM=True, CRLF=2747, bareLF=0.
- `cargo test --test cli_drop_loss_injection` → **2 passed / 0 failed** (non-vacuity harness:
  the injected loss is still detected).
- Applied via byte-preserving text replace (BOM+CRLF retained); `edit` tool is a no-op on
  BOM+CRLF files and was not relied upon.

> **Owner decision requested:** acknowledge this cross-file supporting change so C1-1's
> scope statement becomes "`src/mir.rs` + the test-only `main.rs` hook (debug-only when written) that C1-1's
> invariant forced to be corrected".

---

## A.2 Tests — 2 more (total 10 new in `src/mir.rs`)

Beyond the 8 in CLOSURE §3:

| test | proves |
|------|--------|
| `test_build_cfg_after_renumber_block_is_canonical` | after a block-removing transform + `renumber_blocks`, `build_cfg` succeeds — the real pipeline path is canonical |
| `test_canonicalize_preserves_canonical_ids` | `renumber_blocks` keeps `blocks[i].id == i` |

⇒ `cargo test --lib cfg` and criterion "new tests prove explicit failure (invalid) and
unchanged behaviour (valid)" now cover the **renumber-after-removal** integration, not just
the atomic CFG ops.

---

## A.3 Refreshed evidence (post main.rs fix)

| check | result |
|---|---|
| `cargo test --lib` | **1712 passed / 29 failed / 7 ignored** (`+2` vs CLOSURE §4.2's 1710; the 29 failures are the identical pre-existing families) |
| `cargo test --test cli_drop_loss_injection` | 2 / 0 |
| corpus A/B vs pre-C1-1 (`sweep_c11.csv`, 271 files, `--dump-gate-report`) | **same=271, verdict diffs=0, panics=1** |
| witnesses (25) | ok=25, diffs=0, panics=0 |
| `git diff --check` | exit 0 |
| `src/mir.rs` | CRLF=2247, bareLF=0 |
| `numstat` vs HEAD | `src/main.rs` 172/0, `src/mir.rs` 571/18 |

- The single corpus panic = the **pre-existing** `tests/features/test_auto_deref.sha`
  (`src/mir_to_ir.rs:2212`, LLVM-IR lowering, after the gate report) — independent of C1-1
  (present with and without it), CLOSURE §4.5.
- **Full `cargo test` (all targets) cannot complete**: two integration targets fail to
  **compile** at baseline too — `ownership_gate_real_traversal_tests` and
  `ownership_provable_move_arena_test` (`error[E0432]: unresolved import shahin::ast::LetStatement`;
  the symbol is absent at `df1efa2` as well, both files unmodified). cargo fails fast, so the
  other targets are not reached. `--lib` + targeted `--test` remain the valid references.

---

## A.4 C1-4 disposition — **deferred (necessity not proven)**

Read-only pre-measurement delivered: `AO-MIR-RECORD-LOCATION-SYNC-1B-C1-4-PREMEASUREMENT-01.md`.
- Structural gap is real: the lowering `optimize_mir` bundle removes instructions
  (empirically on **28/459** files) with **no** statement-index reporting, unlike the
  pipeline DCE.
- But not observable: **0/24** non-orphaned drop records have a stale/invalid statement
  index (sensitivity-validated: a `+1` probe yields 24/24 mismatches). Block-removal
  sub-cases are already fail-closed by retire/orphan.
- Per the standing rule *"do not change without proving necessity"*, no lowering-path
  change was made. Documented for a future order (guard-or-shift), to be revisited if a
  witness appears.

---

## A.5 Ask

1. **Acknowledge §A.1** (the test-only `main.rs` hook correction forced by C1-1's invariant; debug-only when written, compiled in release since 2026-12-27).
2. **Close C1-1** on that basis (implementation, 10 tests, corpus/witness A/B, and the
   pre-existing-only failures recorded).
3. Confirm the next sequence item to authorize (one at a time): **C1-6** (move preservation
   across constant folding), **C2** (identity-based move-record retirement), or **C1-4**
   (deferred; would be reopened only on a witness).

No additional scope is requested in this addendum.
