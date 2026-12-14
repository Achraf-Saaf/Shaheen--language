# AO-O-1-ORPHAN-MOVE-SCOPE-READONLY-01 (READ-ONLY AUDIT)

**Package:** O-1 — Move records orphaned by dead code after `return`, producing a
false Move / false Reject.  
**Mode:** READ-ONLY. No production code changes.  
**Base:** `df1efa2` (shared tree).  
**Status:** AUDIT COMPLETE — mechanism proven, necessity proven. A bounded fix
scope is NOT yet authorized.

---

## 1. Mandate

Confirm or refute, by evidence, whether the O-1 observation recorded in
`AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md` section 7 (a valid program rejected with
`OGA-MOVE-FALSE-MOVE` on a record whose anchor is the orphan sentinel) is a real
false Reject, and locate the exact mechanism.

## 2. Known anchors

* `src/mir.rs:414` — `pub const ORPHAN_SENTINEL: usize = usize::MAX;`
* `src/mir.rs:437-473` — `apply_dce_index_shifts`
* `src/ownership_gate.rs:2165-2193` — Direction B, move-record orphan check
* `src/ownership_gate.rs` — `effective_record_location` / `effective_drop_location`

## 3. Method

Read-only inspection of the orphan constant, the DCE re-anchor helper, the
gate's Direction B check, and the effective-location helpers; no build or code
change was required to establish the mechanism.

## 4. Evidence collected

**4.1 Orphaning is produced by DCE, not by lowering.**
`mir.rs:437-473` (`apply_dce_index_shifts`) applies DCE's per-block
removed-statement shift map to every location-keyed record:

* if the record's statement **survived**, it is decremented (order-preserving);
* if the record's statement **was removed**, `loc.statement = ORPHAN_SENTINEL`.

Non-terminal `MirMoveRecord`/`MirDropRecord` are remapped; `terminal` records are
skipped (their anchor is re-derived, see 4.3).

**4.2 The gate's Direction B check is NOT reachability-aware.**
`ownership_gate.rs:2171-2193`, per `MirMoveRecord`:

```rust
let eff = effective_record_location(func, rec);
let served = eff.statement != crate::mir::ORPHAN_SENTINEL
    && emitted.iter().any(|(loc, place)| *loc == eff && *place == rec.place);
if !served { false_move_count += 1; /* OGA-MOVE-FALSE-MOVE */ }
```

The predicate asks only "does an emitted `Operand::Move` exist at
`(effective location, place)`". It never consults block reachability. The
in-source rationale (lines 2166-2170) is deliberate: an orphan is treated as a
*record-loss* defect and "must NOT pass silently (never auto-accepted, never
rebound to a neighbouring instruction)".

**4.3 `terminal` records cannot be the O-1 record.**
`effective_record_location` maps a `terminal` record to the block's final
instruction count (`blocks[..].instructions.len()`, or `0` if the block is
missing) — never `ORPHAN_SENTINEL`. So an O-1 record that reports
`stmt 18446744073709551615` is necessarily **non-terminal and DCE-orphaned**.

**4.4 End-to-end O-1 path.**

1. Lowering emits a `t = s` move and creates a **non-terminal** `MirMoveRecord`
   anchored in the continuation block created for code after `return`.
2. That continuation block is unreachable (nothing jumps to it).
3. `dead_code_elimination` removes its instructions; `apply_dce_index_shifts`
   sets the record's `statement` to `ORPHAN_SENTINEL`.
4. Direction B sees `served == false` -> `false_move_count += 1` ->
   `OGA-MOVE-FALSE-MOVE` -> `Reject`.

The record is **dead code itself**: it can never execute, so it cannot be a
false Move of any real program behaviour. The Reject is therefore a false
Reject of a valid program.

## 5. Findings

* **F-1 (PROVEN, false Reject).** A valid program containing a move in
  unreachable code after `return` is Rejected with `OGA-MOVE-FALSE-MOVE` on a
  DCE-orphaned record. Root cause: Direction B treats *every* orphan as a hard
  record-loss failure, including orphans whose own statement was legitimately
  removed as dead code.
* **F-2 (design tension, not a bug in the intent).** The orphan check is a
  soundness guard for the record<->location sync contract. Suppressing orphans
  wholesale would weaken it. Any remedy must therefore distinguish:
  * an orphan on an **unreachable** anchor (the record is dead too; it cannot
    imply a false Move) — should be an evidence gap / suppressed, and
  * an orphan on a **reachable** anchor (a genuine record-loss defect) — must
    keep failing hard.
* **F-3 (feasibility).** Reachability is computable from the shipping MIR at the
  gate (DFS from the entry block). This mirrors the existing reachability
  reasoning used by the drop/double-free family, so no new machinery is needed.

## 6. Recommendation (NOT yet authorized)

Scope a bounded fix in `ownership_gate.rs` Direction B (and its borrow mirror at
`ownership_gate.rs:2513-2544`): when the orphan's anchor block is unreachable in
the shipping MIR, report the record as an evidence gap (or drop it from the
false-Move accounting) instead of `OGA-MOVE-FALSE-MOVE`. Reachable orphans keep
the current hard failure.

This changes a *verdict-relevant* predicate, so it requires an explicit bounded
scope and owner authorization before any code is touched, exactly as D-1 did.

## Notes

* Read-only. No code change, no git mutation. ASCII only, LF endings.
* Distinct from D-1 (projected-drop re-expansion, already fixed) and from the
  F-PMF3 Defect 2 off-by-one; same family (record<->location), different defect.
