# AO-DROP-MISSING-DROP-FAMILY-READONLY-01

Status: READ-ONLY AUDIT. No code, no scope, no verdict change. Nothing below is
implemented or proposed as decided.

Base: shared tree (uncommitted), gate = the post-O-1 `src/ownership_gate.rs`
(see `AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01-CLOSURE-01.md`).

Origin: the O-1 closure corpus A/B (442 `.sha` fixtures, two binaries differing
only by O-1, both built from this tree) left exactly 6 Rejecting fixtures, three
of which fail on the same obligation code, `OGA-DROP-MISSING-DROP`. This audit
reads the pre-optimize MIR of those three to say which Rejects are honest.

Method: every fixture was run with `--dump-gate-report` and
`SHAHIN_DUMP_MIR_BEFORE`; the MIR below is quoted from that dump. Read-only.

---------------------------------------------------------------------------

## 0. CORRECTION (2026-10-19, same session) -- section 2's conclusion is wrong

Section 2 claimed that fixture A `test_minimal_kaf.sha` is a *benign* false
Reject ("runtime: no leak ... one pointer, freed once"). That is **incorrect**
and is corrected here; the section-2 text below is left verbatim as the
record of the first reading.

Measured counter-evidence (`src/mir_to_ir.rs`):

* `Assign(dest, Use(Copy(T)))` where `T` is a struct that owns strings
  **deep-copies** the owned strings into `dest` (lines 4105-4140: "Copy of a
  struct that owns strings ... deep-copy the owned strings so source and
  destination can be dropped independently").
* `FieldAccess { object: Copy(place) }` likewise deep-copies the owned
  sub-string into the result (lines 5173-5225).

Therefore the field-read temporary owns an **independent second allocation**:
dropping the temporary frees the copy, while the struct local's own string is
never freed -- because the local is never dropped. The program **leaks**, and
`OGA-DROP-MISSING-DROP` on fixture A is an **honest Reject**, not a false one.
The earlier "one pointer, freed once" reading assumed a shallow copy; the
codegen is not shallow.

Consequences (recorded, not implemented):

* The MISSING-DROP family (all three fixtures) is a **lowering completeness**
  family (destruction never emitted for an owner), not a false-Reject family.
  This matches the independent triage class in
  `AO-CORPUS-REJECT-25-TRIAGE-01.md` (G1/G2 = INTENDED, defect owner = the
  shipping lowering).
* No `ownership_gate.rs` change is justified by this family: the gate reports
  the truth; the fix belongs to the lowering (out of this program's authorized
  surface), exactly as the triage document already states.

---------------------------------------------------------------------------

## 1. The gate line under audit

```text
[GATE-OBL] code=OGA-DROP name=drop correctness status=Failed
reason=1 drop-scheduling violation(s): double-drop or missing-drop concrete
counter-evidence (N drop site(s) checked, 0 evidence gap(s))
[GATE-DIAG] [OGA-DROP-MISSING-DROP] missing drop: local K (type id T, registered
is_drop) is dropped NOWHERE and moved NOWHERE in the function
(AC-DROP-I-5 / OAD-D-5b)
```

The rule asserts: a local whose type is registered `is_drop` must be released
exactly once -- by a `Drop` of that local (possibly projected) or by a `Move`
out of it. "Dropped nowhere AND moved nowhere" is treated as a leak.

## 2. Fixture A -- `tests/basics/test_minimal_kaf.sha`

Source (gloss): a struct `{ id: number, name: string }`, one local instance,
its two fields printed, then the function returns.

```text
[OGA-DROP-MISSING-DROP] missing drop: local 0 (type id 17, registered is_drop)
is dropped NOWHERE and moved NOWHERE in the function
```

Pre-optimize MIR, function `w_...drop_...`, `entry: 0`:

* locals: `0` = the struct (TypeId 17), `1` = number temp (TypeId 0),
  `2` = string temp (TypeId 7);
* block 0: `StorageLive(0)`, `Assign(l0 <- StructConstruct{ id: 5, name: "..." })`,
  `Assign(l1 <- FieldAccess{ object: Copy(TypeId 17, l0), field: "id" })`,
  `Call print_i64(l1)`;
* block 1: `Assign(l2 <- FieldAccess{ object: Copy(TypeId 17, l0), field: "name" })`,
  `Call print_str(l2)`;
* block 2: `StorageDead(1)`, `StorageDead(0)`, `Goto(3)`;
* block 3: **`Drop(l2, TypeId 7)`**, `StorageDead(2)`, `StorageDead(1)`,
  `StorageDead(0)`, `Return`;
* `drop_records`: exactly one, for `l2`; `move_records`: none.

Finding. `l0` is never dropped or moved, and the audit is literally right about
the MIR: the struct's own destruction is absent. But the string field's memory
is released -- indirectly, through `l2`, which was filled by a `Copy` of the
whole struct to read a field and is then dropped. So:

* runtime: **WRONG -- see section 0**: with the deep-copy codegen the read
  temporary owns an independent allocation; dropping it frees only the copy,
  and the owner's string leaks (no double free, but a real leak);
* ownership model: the lowering copied an owning aggregate to read one field
  and then dropped the copy instead of the owner. Two places alias one owner.
  This is exactly the shape the model forbids; here it happens to be benign
  only because `l0` is never touched again. **(Superseded: not benign -- with
  the deep-copy codegen the copy is a second allocation and the owner's value
  is never freed; the Reject is honest. See section 0.)**

Surface: `FieldAccess { object: Copy(aggregate) }` and the "temporary owns"
decision are produced by lowering (`ast_to_mir.rs` / drop elaboration), not by
the gate. A gate-side change could not distinguish this case from a real leak
without inventing a fact the MIR does not carry.

## 3. Fixture B -- `examples/e01b_string_concat.sha`

```text
[OGA-DROP-MISSING-DROP] missing drop: local 3 (type id 7, registered is_drop)
is dropped NOWHERE and moved NOWHERE in the function
```

Pre-optimize MIR: block 0 ends in `Call shahin_string_concat(Copy(l0), " ")`
with `destination = Local 3`; block 1 does `Assign(l2 <- Copy(l3))` then
`Call print_str(Copy(l2))`; block 2 drops `l1` and `l0` only;
`drop_records` = { `l1`, `l0` }; `move_records` = none.

Finding. `l3` is the fresh heap string returned by the concat call. It is never
dropped and never moved; the named variable receives only a `Copy` of it. This
is a REAL leak in the emitted program: the gate is reporting the truth here.
The program is resource-unsafe as written, and the Reject is honest.

Surface: again lowering (call result ownership; `Copy` instead of `Move` into
the named local), not the gate.

## 4. Fixture C -- `tests/reproducers/array_recursion.sha`

```text
[OGA-DROP-MISSING-DROP] missing drop: local 0 (type id 11, registered is_drop)
is dropped NOWHERE and moved NOWHERE in the function
```

Pre-optimize MIR, function `w_...`: locals are `0` is the array PARAMETER (source name glossed `m`),
TypeId 11), `1` is the number parameter (source name glossed `index`), `2`, `3` temporaries. The body compares
a temp to 0, `SwitchInt`s to a block that does `StorageDead` and returns 0, and
the otherwise-block returns 0. No `Drop` and no `Move` of the array parameter
appears anywhere; `drop_records` and `move_records` are empty.

Finding. The flagged local is a function PARAMETER of drop-owning type. Whether
"never moved, never dropped parameter" is a leak depends on the language's
parameter ownership contract, which this audit does NOT decide:

* if parameters are OWNED (moved in), the callee must release or forward them
  and the Reject is honest;
* if parameters are BORROWED (the caller owns them), requiring a drop inside the
  callee is a false Reject.

Note that the golden `tests/golden/ownership/error_function_transfer.sha`
implies parameters are not freely transferable, and the counted 0
`drop_sites_checked` shows the audit treats a parameter exactly like a local.

Surface: a semantic ruling first; only then can a file be named. This is the
only one of the three whose resolution might plausibly touch the gate, and only
as a consequence of an owner decision about parameter ownership.

## 5. Cross-cutting question this family raises

"What makes an owning local drop-satisfied" currently means "a `Drop` or a
`Move` whose place names that local (or one of its projections)". Two shapes in
the corpus are not covered by that definition:

1. ownership transferred through a `Copy` of the container (fixture A);
2. ownership freshly created by a call result that is only copied onward
   (fixture B);
3. a parameter that the callee never touches (fixture C).

Shapes 1 and 2 are lowering questions (`ast_to_mir.rs` and the drop/elaboration
passes are foreign-owned). Shape 3 is a language-semantics question.

## 6. Consequence for the O-1 work

None. O-1 is closed and its A/B is clean (1 fixture changed, Reject -> Accept).
This family is separate, unadjudicated, and NOT claimed as fixed by O-1.

## 7. Explicitly not done

* No code change of any kind.
* No verdict, obligation, statistic, or diagnostic changed.
* No scope proposed as decided; the owner rules first.
