# AO-DROP-DOUBLEDROP-REINIT-PREDICATE-READONLY-01

Status: READ-ONLY FINDING. No code, no scope, no verdict change, nothing
implemented. Recorded so the measurement is not lost.

Date: 2026-10-19. Base: shared tree (uncommitted), gate = post-O-1
`src/ownership_gate.rs`.

---------------------------------------------------------------------------

## 1. What was measured

The exactly-once drop check (`AC-DROP-I-5 / OAD-D-5a`) grades a second `Drop` of
the same place inside one block as a double-drop when there is no intervening
re-initialisation (`src/ownership_gate.rs:3089-3133`). The predicate is:

```rust
let between_reinit = sj >= si + 1
    && block.and_then(|b| b.instructions.get(si + 1..sj)).is_some_and(|mid| {
        mid.iter().any(|instr| {
            matches!(instr, Instruction::Assign(dest, _) if *dest == ordered[i].1)
        })
    });
```

`ordered[i].1` is the dropped place. After the D-1 projected-drop re-expansion
the emitted drops carry a **projection** (`Local { 0, [Field(1)] }`), so a
whole-local re-initialisation `Assign(Local { 0, [] }, ...)` is compared by
*equality* against `Local { 0, [Field(1)] }`, does not match, and the second
drop is reported as a double-drop even though the whole local was
re-initialised in between.

## 2. Reproduction (two probes)

Program shape: a struct with one scalar field and one owning (string) field; bind
one local; then **overwrite the whole local**.

| probe | verdict | diagnostics |
|---|---|---|
| `A:\opencode_tmp\mc\probe\p7_reinit_whole_control.sha` (overwrite by a fresh struct literal) | `Reject` | `OGA-DROP-DOUBLE-DROP`: place `Local { 0, [Field(1)] }` "dropped again at block 0 stmt 9 with no intervening reinit" -- while `Assign(l0, ...)` re-initialises the whole local at stmt 4 |
| `A:\opencode_tmp\mc\probe\p8_overwrite_by_call.sha` (overwrite by a call result) | `Reject` | **only** `OGA-DROP-DOUBLE-DROP` (same message, block 1 stmt 5, reinit `Assign(l0, Use(Copy(l1)))` at block 1 stmt 1) |
| `A:\opencode_tmp\mc\probe\p8_narrow_assign_control.sha` (assign a scalar *field*) | `Accept` | negative control: no owning field is re-initialised |

MIR (pre-optimize) of `p8_overwrite_by_call`, function `w_main`:

```
block 0: Assign(l0 <- StructConstruct{ <string literal> }); StorageLive(1); Constant(<str>); Call -> 1
block 1: Drop(l0.[Field(1)])            <- destruction of the OLD value
         Assign(l0 <- Use(TypeId17, Copy(l1)))   <- WHOLE-LOCAL reinit
         Assign(l2 <- FieldAccess{ Copy(l0), field 0 })
         Drop(l0.[Field(1)])            <- destruction of the NEW value at scope exit
         Return(Copy(l2))
block 3: Drop(l1); Drop(l1); Drop(l0.[Field(1)]); Drop(l0.[Field(1)]); Return
```

So the diagnostic sentence "with no intervening reinit" is factually wrong for
this shape: there *is* an intervening whole-local re-init. The relevant
projection-aware relation already exists in the same file as
`dbl_covers(a, b)` (`ownership_gate.rs:1213-1225`, "a covers b"): an intervening
`Assign(dest, _)` re-initialises a dropped place `p` iff `dbl_covers(dest, p)`.

## 3. Adjudication: NOT a false Reject (so no code change is proposed)

The verdict is honest in both probes, for a different and independent reason:

* `p8_overwrite_by_call`: the call-result temporary `l1` is `StorageDead`-ed on
  the reachable path (block 1) with **no `Drop` on that path** (its drop records
  live in the unreachable block 3). The temporary's owned string is therefore
  never released on the reachable path -- the program leaks. (The missing-drop
  check does not fire because it is record-based: a local with a drop record
  anywhere in the function is not "dropped nowhere".)
* `p7_reinit_whole_control`: same shape plus the same record-level artifact (the
  sweep appears both in the reachable continuation block and in a second,
  unreachable sweep block).

Therefore this is a **diagnostic-accuracy** defect (a wrong sentence on a real
Reject), not a false-Reject defect. Per the standing rule ("do not change
without proving necessity"), no change is proposed; the projection-aware
predicate is recorded here only as the fix shape if a *valid* program is ever
measured to hit it.

## 4. Related, separately recorded

* The `Drop`-record `OGA-DROP-RETIRED ... (Unreachable)` rows show the O-1
  reachability classifier already sees those blocks as unreachable; the
  missing-drop check does not consult it (record-based). Recorded, not changed.
* The MISSING-DROP family itself is an honest-Reject / lowering-completeness
  family: see the correction banner in
  `AO-DROP-MISSING-DROP-FAMILY-READONLY-01.md` section 0.
