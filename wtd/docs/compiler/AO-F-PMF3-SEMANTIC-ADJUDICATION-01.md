# AO-F-PMF3-SEMANTIC-ADJUDICATION-01

**Work package:** F-PMF3 SEMANTIC ADJUDICATION
**Type:** READ-ONLY adjudication. No implementation. No semantic change. No Git mutation.
**Status:** DELIVERED (investigation closed; remediation NOT started in this package).
**Date:** 2026-10-16

This document adjudicates the F-PMF3 defect: a **field read bound to a variable**
(`متغير ز = ن.حقل`) makes the authority record a canonical `Move`, but the default
(production) MIR carrier lowers the read as a `Copy` with **no** carrier move record.
The result is a **false Reject of a legal program** on the default shipping path.

The document establishes (a) the exact default-production path, (b) the semantic
fact and the precise place it names, (c) the lowering trace from source to MIR
operand, (d) how the gate consumes the fact and the carrier, (e) the drop schedule
and what it assumes, (f) a reproducer case matrix, and (g) the smallest remediation
consistent with the existing, independently-written components.

Every claim is either a code trace with a file path + line range, or a reproducible
command result. Nothing is asserted from intuition. The one **genuine semantic
decision is left to the owner** and is flagged explicitly (Section 10).

---

## 0. Preflight

| Item | Value |
|---|---|
| Repository root | `A:\wtd` |
| Crate | `A:\wtd\wtd` |
| Branch | `milestone/i9.3` |
| HEAD | `df1efa21163294ed85ada81906b8ae34d5020691` |
| Staged | **0** files |
| Working tree | preserved (staged/unstaged/untracked untouched) |

**Git was not mutated.** Only read-only commands were used. No source file, test
file, spec, registry, or gate policy was modified by this package. The only file
this package writes is this report.

Build/run environment (unchanged from the preceding packages):

* Binary: `A:\opencode_tmp\shahin_t2\debug\shahin.exe`
* Default-path invocation: run with `cwd = A:\wtd\wtd`, flags
  `--dump-gate-report --dump-gate-records`, stderr captured to a file.
* `SHAHIN_NO_MIR_OPT` was **not** used for the reported runs (the default path
  includes the lowering optimizer, `ast_to_mir.rs:6879`).

---

## 1. The reproducer and observed evidence

### 1.1 Core reproducer (F-PMF3)

```shahin
هيكل م { حقل: نص }
دالة foo() {
    متغير ن = م { حقل: "ق" };
    متغير ز = ن.حقل;
}
```

Observed on the **default production path** (`--dump-gate-report`):

```
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-UAM  name=use-after-move  status=Failed
    reason=... 0 emitted Move end-point(s) ...; 0 use-after-move; 0 false-Move(s);
            1 false-Copy(s); 0 Derived-MIR resolution(s); 0 evidence gap(s)
[GATE-OBL] code=OGA-MOVE name=move semantics status=Failed
    reason=... 0 true Move(s) class-verified ...; 1 false-Copy(s); 0 evidence gap(s)
[GATE-OBL] code=OGA-DROP name=drop correctness status=Failed
    reason=1 drop-scheduling violation(s): double-drop or missing-drop concrete
           counter-evidence (2 drop site(s) checked, 0 evidence gap(s))
[GATE-DIAG] [OGA-UAM-FALSE-COPY] canonical move fact #FactId(0) (node NodeId(0),
    class Bind)  has NO carrier move record -- the authority's guaranteed move was
    never performed (false Copy)
[GATE-DIAG] [OGA-MOVE-FALSE-COPY] golden MoveFact #FactId(0) (node NodeId(0)) was
    never executed as a move -- the semantic transfer promise is false Copy
[GATE-DIAG] [OGA-DROP-MISSING-DROP] missing drop: local 0 (type id 17, registered
    is_drop) is dropped NOWHERE and moved NOWHERE in the function
    (AC-DROP-I-5 / OAD-D-5b)
```

`[GATE-REC]` for this function: `move_records=0`, `drop_records=2` (locals 2 and
1), i.e. **no** drop record for local 0 (the struct `ن`).

So on the default path: **authority fact present, carrier record absent, struct
drop omitted** — three mutually inconsistent states on one legal program.

### 1.2 Case matrix (default path, all fixtures run at HEAD)

| # | Reproducer shape | Verdict | false-Copy | use-after-move | drop violation |
|---|---|---|---|---|---|
| A | Bind, **non-Copy** field read (`متغير ز = ن.حقل`, `حقل: نص`) | **Reject** | 1 (`Bind`) | 0 | 1 (missing local 0) |
| B | Bind, **Copy** field read (`حقل: عدد`) | **Accept** | 0 | 0 | 0 |
| C | Bind, same non-Copy field read **twice** | **Reject** | 2 | 0 | 1 |
| D | Bind, **two disjoint** non-Copy fields (`ن.حقل`, `ن.حقل2`) | **Reject** | 2 | 0 | 1 |
| E | Bind, non-Copy field read **then whole `ن`** | **Reject** | 1 | 0 | 1 |
| F | Bind, whole-struct move `متغير ز = ن` (control) | **Accept** | 0 | 0 | 0 |
| G | **Return** host, non-Copy field read (`رجع ن.حقل`) | **Reject** | 1 (`Return`) | 0 | 1 (+ retired drops) |
| H | **StructField** host, bare identifier (`م { أ: س }`, `س: نص`) | **Reject** | 1 (`StructField`) | 0 | 0 |
| I | **StructField** host, field read (`ك { أ: ن.حقل }`) | **Reject** | 1 (`StructField`) | 0 | 1 |
| J | **Call argument** host, non-Copy field read (`bar(ن.حقل)`) | **Reject** | 0 | 0 | 1 |
| K | Bind, field read then **dest re-init** (`ز = "ج"`) | **Reject** | 1 | 0 | 1 |
| L | whole `ن` **then** field read (`متغير و = ن; ... ن.حقل`) | Reject by an **earlier** pass (`E30003` use-of-moved), no gate verdict | - | - | - |
| M | Bind, mixed Copy + non-Copy field reads | **Reject** | 1 (only `نص`) | 0 | 1 |

Interpretation:

* **D is a legal program** (partial moves of two distinct fields are independent)
  and is **falsely Rejected**. This is the strongest single piece of evidence that
  F-PMF3 is a false-Reject defect, not "the gate correctly refusing a bad program".
* **E** shows the carrier gap also **masks a genuine use-after-partial-move**: after
  `متغير ز = ن.حقل`, `ن` is partially moved, so `متغير و = ن` is illegal, yet the gate
  reports `use_after_move=0`. The real error is not caught on this path.
* **H** shows the same defect class for a non-projection source: a bare-identifier
  value fed to a struct-literal field is not served either (the struct-literal
  door is not a consuming door — Section 6.4).
* **J** shows a *different* failure mode: call arguments get **no** authority fact
  (`UAM/MOVE Satisfied`) yet still produce `OGA-DROP-MISSING-DROP` (the field is
  treated as moved by the drop schedule but nothing records it). This is adjacent,
  not the F-PMF3 Bind case, and is flagged as a boundary (Section 9).

---

## 2. Exact default-production path trace

The default path is the shipping path; the `--arena` path is opt-in
(`main.rs:785` `use_arena`, branch `main.rs:1305`, `ArenaToMir::new` at
`main.rs:1455-1459`) and is out of scope here (already adjudicated in
`AO-ARENA-CARRIER-ADJUDICATION-01.md`).

For the F-PMF3 reproducer the default path is:

```
lex -> parse -> normalize
  -> semantic analysis (SemanticArena)
  -> SemanticArena::materialize_move_facts_ast(all_programs)      [main.rs:2135]
  -> SemanticArena::materialize_borrow_facts_ast(all_programs)    [main.rs:2139]
  -> ast_to_mir::generate_mir_from_program(...)                   [main.rs:2142]
       -> AstToMir::generate_mir(program)                         [ast_to_mir.rs:388]
            -> lower_variable(...)                                [ast_to_mir.rs:2110]
                 -> lower_consuming_expression(value, ...)        [ast_to_mir.rs:2264]
                      -> lower_expression(value, ...)             [ast_to_mir.rs:2058]
                           -> lower_field_access(...)             [ast_to_mir.rs:4146]
            -> nll::insert_automatic_drops(func, semantic)        [ast_to_mir.rs:592]
            -> drop_elaboration::elaborate_drops(func, ...)       [ast_to_mir.rs:595]
            -> borrow_check::borrow_check(func, ...)              [ast_to_mir.rs:624]
                 (which runs a second elaborate_drops internally)
       -> mir_optimize::optimize_mir_maintaining_records(func)    [ast_to_mir.rs:6879]
  -> OwnershipForward::new(...).evaluate(&mir)                    [main.rs path]
```

Every stage above is on the tested path for the reproducer (the reproducer uses
no CLI bypass).

---

## 3. The semantic fact and the precise place

### 3.1 What the authority records

`SemanticArena::materialize_move_facts_ast` (`semantic_arena.rs:3952`) walks each
statement (`walk_ast_statement`, `semantic_arena.rs:4044`). For a `VarStatement`
(`semantic_arena.rs:4052-4061`) it calls:

```
maybe_record_move_fact_ast(MoveTransferClass::Bind, value, scopes, next_id)
```

with `value = ن.حقل` (a `FieldAccess`). `maybe_record_move_fact_ast`
(`semantic_arena.rs:4230`) then:

1. resolves the place root via `root_symbol_of_place_ast` (`semantic_arena.rs:4312`),
   which **recurses through `FieldAccess`** to the base identifier `ن`;
2. keys the fact by the **`FieldAccess` span** (`move_fact_by_span.insert(fa.span, id)`);
3. resolves the **field's** type via `resolve_value_type_ast` (`semantic_arena.rs:4396`);
4. records only if the field's `PropertyClass` is non-Copy.

The resulting fact is:

```
MoveFact { kind: Bind,
           source: <FieldAccess NodeId of ن.حقل>,
           host:   <the VarStatement/let>,
           root:   <SymbolId of ن> }
```

and it is anchored in `move_fact_ids[<FieldAccess NodeId>] = FactId(0)`.

The materializer's own post-check (`semantic_arena.rs:3963-3970`) fails the whole
carrier closed if any recorded fact classifies `Copy`; the fact therefore
positively asserts "this place is a non-Copy transfer" — i.e. **the authority's
contract is that `ز = ن.حقل` moves the non-Copy field out of `ن`**.

### 3.2 The precise place

* Global root: local for `ن` (struct `م`, type id 17).
* Projection: `Projection::Field(<index of حقل>)`.
* Value type: `نص` (type id 7 in the reproducer run; `PropertyClass::Move`).

This is exactly `Place::Local { local: <ن>, projection: [Field(idx)] }`.

### 3.3 Same mechanism for the other hosts

`walk_ast_expression` (`semantic_arena.rs:4137`) records the same shape for:

* `Return` (`رجع ن.حقل`) -> class `Return`;
* `Assign` where the LHS is a field store or a bound identifier -> class `Assign`;
* `StructField` (struct-literal field value) -> class `StructField`.

All four hosts route through the **one** recording door
(`maybe_record_move_fact_ast`). The carrier, however, has exactly **one**
fact-anchoring site (Section 5). That asymmetry is the defect.

---

## 4. The lowerer's documented intent (for contrast)

`lower_consuming_expression`'s doc comment (`ast_to_mir.rs:2040-2050`) states its
purpose verbatim:

> Lower a variable read consumed by a transfer host (**binding, assignment,
> struct-field value, return value**).

and (L2071-2080):

> Emit the canonical Move (and its carrier record) for **EVERY fact-carrying
> consuming use** ... Whether a use-after-move is real is decided path-sensitively
> (by NLL and the gate), not here.

So the documented contract of the single consuming door is **all four hosts** and
**every fact-carrying use**. The implementation (Section 5) delivers only the
`Identifier` sub-case of those.

---

## 5. Lowering trace: source expression -> MIR operand

### 5.1 The single fact-anchoring site

`lower_consuming_expression` (`ast_to_mir.rs:2051`):

```
2058:  let (operand, next_block) = self.lower_expression(expr, mir, block);
2064:  if let Some(ident) = expr.as_any().downcast_ref::<crate::ast::Identifier>() {
2065:      if let Operand::Copy(_, place) = &operand {
2070:          if let Some(fact) = self.semantic.move_fact_for_span(&ident.span) {
...
2094:              mir.add_move_record(MirMoveRecord { place: place.clone(), ty,
2097:                    location: ..., terminal, fact: Some(fact) });
2101:              return (Operand::Move(ty, place.clone()), next_block);
```

Two facts about this site:

* It is the **only** call to `add_move_record` in the carrier (`ast_to_mir.rs:2094`;
  confirmed by grepping `move_fact_for_span|add_move_record`).
* The flip is gated on `expr` being an **`Identifier`** (`ast_to_mir.rs:2064`).
  A `FieldAccess` source therefore never enters the block: no record is emitted
  and the operand stays `Copy`.

### 5.2 Why a `FieldAccess` RHS is a `Copy`

`lower_field_access` (`ast_to_mir.rs:4146`) for the object `ن`:

1. lowers the object (`ast_to_mir.rs:4213-4214`);
2. **un-moves** the struct object if it needs drop (`ast_to_mir.rs:4216-4228`):

   > `// Field access should be a partial move, not a full-struct move.`

   it converts the object operand `Move(ن)` back to `Copy(ن)` so the struct can be
   dropped at scope exit;
3. emits a fresh temporary and a read rvalue (`ast_to_mir.rs:4282-4292`):

   ```
   Assign( temp, Rvalue::FieldAccess { result_ty, object: Copy(ن), field, struct_type } )
   ```

4. returns `Operand::Copy(type_id, temp)` with the comment
   (`ast_to_mir.rs:4294-4298`): `// Field access extracts a sub-value ... always Copy`.

So the emitted instruction is a **read into a temp**, and the consuming door
returns that temp as a `Copy`. The fact keyed by the `FieldAccess` span is never
looked up.

Note the internal contradiction already present in this one function: L4216-4218
says field access "should be a partial move", but L4294-4298 returns `Copy`.

### 5.3 The consuming door is the only place a move carrier can be emitted

Because `lower_variable` calls `lower_consuming_expression` for the value
(`ast_to_mir.rs:2264`), and `lower_consuming_expression` only flips `Identifier`,
the field-read transfer has no path to a carrier record. This is the F-PMF3 root.

### 5.4 Why the whole-place move works (control)

For `متغير ز = ن` (F in the matrix) the source is an `Identifier`, so the
L2064 `Copy -> Move` flip fires, a `MirMoveRecord{place: local(ن), fact}` is
added, and the gate sees a served fact. `F` is `Accept`. This is the exact
behaviour the field case is missing.

### 5.5 The field-store fix (F-PMF2) is the template

The already-shipped F-PMF2 fix (`ast_to_mir.rs:5149-5179`) shows the intended
pattern for a projected transfer:

```
5161:  let (right_op, b2) = self.lower_consuming_expression(infix.right, ...);
5167:  let field_ty   = self.intern_type(fields[field_idx].1.clone());
5168:  let field_place = Place::Local { local: base_local,
5170:                          projection: vec![Projection::Field(field_idx as u32)] };
5173:  Assign(field_place, Rvalue::Use(field_ty, right_op.clone()))
```

i.e. it (a) lowers the RHS through the consuming door, and (b) materialises the
**projected place** `base.field`. F-PMF2 only *works* because its reproducer's RHS
was an `Identifier`. F-PMF3 is the read-side mirror where the RHS itself is the
projection, and the door has no `FieldAccess` arm.

---

## 6. Gate consumption

### 6.1 false-Copy (OGA-UAM / OGA-MOVE)

`evaluate_uam` (`ownership_gate.rs:1665`) audits provenance in
`ownership_gate.rs:1866-1892`:

```
1870:  for (node, fact) in &canonical_move.move_fact_ids {
1871:      let served = mir_functions.iter().any(|f|
1873:              f.move_records.iter().any(|r| r.fact == Some(*fact)))
1874:          || derived_facts.contains(fact);
1875:      if !served { false_copy_count += 1; ... OGA-UAM-FALSE-COPY }
```

So **every** recorded fact must be served by a carrier `MirMoveRecord` carrying
that `FactId`. The field-read fact exists; no record serves it; hence
`false_copy_count += 1`. OGA-MOVE computes the same count independently
(`ownership_gate.rs:2212`, `OGA-MOVE-FALSE-COPY`). The obligation fails on
`false_copy_count > 0` (`ownership_gate.rs:1894`, `2263`) -> hard Reject.

### 6.2 missing-drop (OGA-DROP)

The missing-drop rule (`ownership_gate.rs:2945-2978`):

```
2953:  for (local_id, decl) in func.locals.iter().enumerate() {
2954:      if type_props.need_drop(decl.ty.0) != DropClass::Drop { continue; }
2957:      let has_drop     = drop_records.iter().any(|r| r.place.local() == local_id);
2960:      let has_emission = dropped_locals.contains(&local_id);
2962:      let has_move     = move_records.iter().any(|r| r.place.local() == local_id);
2966:      if !has_drop && !has_emission && !has_move { ...OGA-DROP-MISSING-DROP }
```

For local 0 (`ن`, struct `م`, registered `is_drop`): no drop record, no emitted
drop, and **no move record** -> missing-drop.

Crucially, `has_move` tests `r.place.local() == local_id`. A projection move record
`Place{local: 0, projection: [Field(idx)]}` would satisfy it. So **the same carrier
record that clears false-Copy also clears missing-drop**. The two symptoms are one
root cause.

### 6.3 Why the gate misses the real error in case E

The use-after-move scan (`ownership_gate.rs:1830-1864`) iterates
`func.move_records` and calls `scan_use_after_move_p`. With **no** move record for
the partial move, the later whole-`ن` read is not flagged. The carrier gap thus
also degrades the gate's ability to catch a genuine error.

### 6.4 StructField / call-argument hosts

* **StructField**: `lower_struct_literal` (`ast_to_mir.rs:3853`) lowers struct
  literal field values via `lower_expression`, **not** `lower_consuming_expression`.
  So even a bare identifier (case H) never reaches the flip -> false-Copy. This is
  a **second instance** of the same class (authority records a transfer; the
  carrier door is not the consuming door).
* **Call argument**: call sites do route arguments through
  `lower_consuming_expression` (e.g. `ast_to_mir.rs:5539, 5584, 6064, 6536`), but
  `walk_ast_expression` records **no** fact for call arguments, so there is nothing
  to serve (case J shows `UAM/MOVE Satisfied`). The drop schedule still treats the
  field move as having happened (Section 7), producing `OGA-DROP-MISSING-DROP`.
  This is adjacent and unproven (Section 9).

---

## 7. Drop schedule trace

### 7.1 Pipeline

`nll::insert_automatic_drops(func, semantic)` (`ast_to_mir.rs:592`) inserts the
scope-exit destruction points; `drop_elaboration::elaborate_drops(func, ...)`
(`ast_to_mir.rs:595`) refines them; `borrow_check` (`ast_to_mir.rs:624`) runs a
second elaboration internally. `DropStyle` (`drop_elaboration.rs:27-49`) has
`Dead | Static | Conditional | Open`; the header (`drop_elaboration.rs:8-19`)
states `Moved -> no drop` and `Partially moved -> open drop per field`.

### 7.2 The drop schedule treats a `FieldAccess` **read** as a partial move

`collect_init_states` (`drop_elaboration.rs:587`), in the `Assign` arm:

```
606:  // Detect field access on struct locals -> marks the struct's field as "moved out"
607:  // so the struct-level drop will skip that field (avoid double-free)
608:  if let Rvalue::FieldAccess { object, field, struct_type, .. } = rvalue {
609:      if let Operand::Copy(_, base_place) = object {
611:          if let Some(field_idx) = self.find_field_index(struct_type, field) {
613:              self.mark_field_moved(base_local, field_idx);
```

`mark_field_moved` (`drop_elaboration.rs:709-712`) inserts
`field_init_states[(local, field)] = Uninit` and adds the local to
`partially_moved_locals`. The `Open` expansion (`drop_elaboration.rs:798-810`)
then skips any field whose `field_init_states` is `Uninit`.

Because `lower_field_access` **always** emits `Rvalue::FieldAccess{object: Copy(ن)}`
(`ast_to_mir.rs:4282-4292`), the drop schedule marks `ن.حقل` moved and drops no
field — and since the whole-struct arm is replaced by the per-field expansion,
there is no `Drop(ن)` at all. That is why local 0 is "dropped NOWHERE".

**Key observation:** the drop schedule already assumes the very partial move the
authority asserts. The carrier alone fails to record it.

### 7.3 The drop schedule can also derive the partial move from a real MIR move

`MoveData::build_from_mir` (`move_tracking.rs:104`) records a move for
`Rvalue::Use(_, Operand::Move(_, moved_place))` (`move_tracking.rs:137-138`),
including a **projected** `moved_place`. `collect_init_states`
(`drop_elaboration.rs:632-648`) then reads `md.moves_at(&location)` and, for a
move whose path has exactly one `Projection::Field`, calls `mark_field_moved`.
Pre-optimization `block.id == block index` (`mir.rs:861-863`, `add_block` assigns
`id = blocks.len()` before pushing), so the location keys match at the point drop
elaboration runs.

**Consequence:** a correctly-emitted projection `Operand::Move` in the MIR is
*sufficient* for correct partial-move drop scheduling. The
`Rvalue::FieldAccess`-as-partial-move arm (7.2) is a parallel, redundant mechanism,
not the only one.

---

## 8. What each component's contract already says

| Component | Location | Says |
|---|---|---|
| Authority (Path B materializer) | `semantic_arena.rs:4230-4343` | `ز = ن.حقل` is a non-Copy transfer of the projected place -> `Bind` `MoveFact` keyed by the `FieldAccess` span |
| Consuming door (doc) | `ast_to_mir.rs:2040-2050` | covers binding, assignment, struct-field value, return value; every fact-carrying consuming use |
| Consuming door (impl) | `ast_to_mir.rs:2064` | flips **only** `Identifier` |
| `lower_field_access` (comment) | `ast_to_mir.rs:4216-4218` | `// Field access should be a partial move, not a full-struct move` |
| `lower_field_access` (return) | `ast_to_mir.rs:4294-4298` | returns `Operand::Copy` |
| Drop elaboration | `drop_elaboration.rs:606-613, 632-648, 798-810` | a field read is a partial move; the moved field is not dropped |
| Gate UAM contract (test) | `ownership_gate.rs:6855` | same-field read-after-move **is** a use-after-move (only meaningful if the read moves) |
| Gate UAM contract (test) | `ownership_gate.rs:6904` | disjoint-field moves are clean (legal program must Accept) |
| Gate false-Copy rule | `ownership_gate.rs:1870-1892` | every recorded fact must be served by a carrier record |

**Four of five independently-written components agree that a non-Copy field read
in a consuming position is a partial move.** The outlier is the *return value* of
`lower_field_access` (`ast_to_mir.rs:4294-4298`) plus the `Identifier`-only gate at
`ast_to_mir.rs:2064`, which together are the F-PMF3 defect.

---

## 9. Boundary of this adjudication

* In scope: the projection-read transfer hosts (`Bind`, `Assign`, `Return`) on the
  default path, plus the `StructField` host as a second instance of the same class.
* Adjacent, **unproven here**: the call-argument host (case J) — no authority fact
  is recorded, yet the drop schedule marks the field moved, producing
  `OGA-DROP-MISSING-DROP`. Whether call arguments are a transfer host by contract,
  and whether the drop schedule's `FieldAccess` rule should apply to them, is a
  separate question and is **not** decided here.
* Non-consuming field reads (e.g. a read used in an expression rather than a
  transfer host) are interactions of the same drop rule and are **not** adjudicated.
* The `--arena` path is out of scope (already adjudicated).

---

## 10. Minimum owner decision (not taken here)

The single genuine semantic decision is:

> **When a non-Copy field is read out of a struct in a consuming position
> (`Bind` / `Assign` / `Return` / `StructField`), is the read a partial move of the
> field (the reading of which must produce a projection `Operand::Move` plus a
> carrier record), or a by-value copy (the authority must stop recording a fact,
> and the drop schedule's `FieldAccess`-as-partial-move rule must be retired)?**

Evidence weight, not a unilateral choice:

* **"Partial move"** is supported by the authority materializer, the drop
  elaborator (twice over: `FieldAccess` rule *and* MoveData rule), the
  `lower_field_access` comment, and the gate UAM tests (L6855/L6904). It is also
  the only reading that avoids double-ownership (otherwise both the struct field
  and the destination own the same non-Copy value, and the field's drop is
  suppressed while the destination's is emitted).
* **"By-value copy"** would require changing the authority, the drop elaborator in
  two places, and two gate tests. It is inconsistent with three independently
  written components.

The owner's earlier instruction ("Do not decide semantics by intuition or by making
a test pass") is the reason this is stated as a decision to confirm rather than a
change to apply.

---

## 11. Smallest correct remediation (recommended; NOT implemented here)

**Recommendation (carrier-side), assuming the owner confirms "partial move":**

1. **Extract the projected-place helper.** The place construction is currently
   inlined in the F-PMF2 field-store fix (`ast_to_mir.rs:5141-5171`). Factor it
   into one helper, e.g.

   ```text
   fn projected_place_of_field_access(&mut self, fa: &FieldAccess, mir)
       -> Option<(Place, TypeId, FieldId)>
   ```

   returning the base local, the `Projection::Field(idx)` place, the field type,
   and the field index.

2. **Teach the single consuming door the projection case.**
   In `lower_consuming_expression` (`ast_to_mir.rs:2051`), extend the source match
   at `ast_to_mir.rs:2064` from `Identifier`-only to:

   * `Identifier` -> existing behaviour (`move_fact_for_span(ident.span)`);
   - `FieldAccess` -> `move_fact_for_span(fa.span)`; when found and
     `projected_place_of_field_access` resolves, emit

     ```
     MirMoveRecord { place: <projected place>, ty, location, terminal,
                     fact: Some(fact) }
     ```

     and return `Operand::Move(ty, projected_place)`.

   This clears false-Copy (Section 6.1) **and** missing-drop (Section 6.2) with one
   record, and restores the use-after-move scan for partial moves (6.3).

3. **Second instance (same class, if the owner wants it in the same package):**
   route `lower_struct_literal` field values (`ast_to_mir.rs:3853`) through
   `lower_consuming_expression` so the `StructField` host is served (case H/I).

**Design fork requiring an owner decision (documented, not chosen):**

Emitting the projection `Move` while `lower_expression` has *also* emitted the
`Rvalue::FieldAccess` read into a temporary leaves an intermediate temp that still
gets a drop record. Two consistent variants exist:

* **V-min (minimal verdict-clearing):** keep the `FieldAccess` temp emission (the
  drop schedule at `drop_elaboration.rs:606-613` keeps working) and additionally
  emit the projection `Move` + record. Clears false-Copy and missing-drop; leaves a
  now-dead temp that is still dropped (a code-generation concern, not a gate
  verdict).
* **R-full (fully correct):** for a fact-carrying consuming `FieldAccess`, bypass
  the read-into-temp in `lower_field_access` and emit only the projection
  `Operand::Move`; rely on the drop schedule's **MoveData** rule
  (`drop_elaboration.rs:632-648`) to mark the field moved. This retires the temp
  but depends on the MoveData location cross-check (7.3) staying valid.

The choice between "minimal verdict-clearing" and "fully-correct MIR shape" is the
owner decision to record before implementation.

**Rejected alternatives (for the record):**

* *Authority-side*: stop recording a `Bind` fact for a non-identifier `FieldAccess`.
  Rejected: double-ownership (both field and destination drop the same value),
  contradicts `drop_elaboration.rs:606-613`, and contradicts gate tests
  `ownership_gate.rs:6855` / `6904`.
* *Drop-side*: stop treating `Rvalue::FieldAccess` as a partial move. Rejected for
  the same double-free reason, and it is outside the drop contract
  (`AO-DROP-B1-REMEDIATION-CONTRACT-01.md`, `AO-DROP-SCHEDULE-FIX-01`).

---

## 12. Acceptance criteria for the follow-up implementation package

When (and only when) the owner authorises the remediation:

1. Cases A, C, D, E, G, H, I, K, M above must change from `Reject` to a verdict
   consistent with the contract (legal programs: `Accept`; genuine
   use-after-partial-move in E must be `Reject` **via OGA-UAM use-after-move**, not
   via false-Copy).
2. Case B (Copy field) and case F (whole move) must remain `Accept` (no regression).
3. Case L remains rejected by the earlier `E30003` pass (no change).
4. `OGA-PROV`, `OGA-BORROW`, `OGA-NLL` must be unaffected.
5. No change to `Accept`/`Reject`/`Unavailable` semantics, the `Unavailable` cap,
   verdict precedence, or the gate obligation/diagnostic formats.
6. The remediation must be shown on the **default** path with
   `--dump-gate-report`/`--dump-gate-records`, with and without
   `SHAHIN_NO_MIR_OPT`, and must keep move/drop record coordinates in sync through
   `optimize_mir_maintaining_records` (WP-H/C1-6 invariants: the optimizer must not
   erase, retarget, or reorder a committed move/borrow).
7. The 28 pre-existing lib-test failures at `df1efa2` are out of scope and must not
   be "fixed".

---

## 13. Non-goals / explicit non-claims

* No source, test, spec, gate-policy, or registry change was made by this package.
* No language semantics were changed or unilaterally decided.
* The call-argument host and non-consuming field reads are **not** adjudicated
  (Section 9).
* No claim is made about the `--arena` path (see its own report).

---

## Appendix A - Reproducer commands

All runs used `cwd = A:\wtd\wtd`, binary
`A:\opencode_tmp\shahin_t2\debug\shahin.exe`, and redirected stderr to a file:

```
shahin.exe <fixture.sha> --dump-gate-report --dump-gate-records
```

Fixtures used (in `A:\opencode_tmp\pmf3\`):

```
read_fld_str.sha            هيكل م { حقل: نص }
                            دالة foo() { متغير ن = م { حقل: "ق" }; متغير ز = ن.حقل; }

read_fld_num.sha            هيكل م { حقل: عدد } ... متغير ز = ن.حقل;

read_fld_twice.sha          ... متغير ز = ن.حقل; متغير و = ن.حقل;

read_two_fields.sha         هيكل م { حقل: نص ، حقل2: نص } ...
                            متغير ز = ن.حقل; متغير و = ن.حقل2;

read_fld_then_whole.sha     ... متغير ز = ن.حقل; متغير و = ن;

whole_move.sha              ... متغير ز = ن;

ret_fld_str.sha             دالة foo() -> نص { ... رجع ن.حقل; }

structfield_ident.sha       متغير س = "ق"; متغير ك = م { أ: س };

structfield_fld.sha         متغير ك2 = ك { أ: ن.حقل };

arg_fld_str.sha             دالة bar(س: نص) { } ... bar(ن.حقل);

read_fld_reinit_dest.sha    ... متغير ز = ن.حقل; ز = "ج";

read_after_whole.sha        ... متغير و = ن; متغير ز = ن.حقل;   (E30003)
```

(Struct field separators in fixtures use the Arabic comma `،`; `;` is not accepted
by the declaration parser.)

## Appendix B - Key source locations

| Symbol | File:line |
|---|---|
| `materialize_move_facts_ast` call | `main.rs:2135` |
| `generate_mir_from_program` call | `main.rs:2142` |
| `materialize_move_facts_ast` | `semantic_arena.rs:3952` |
| `walk_ast_statement` (VarStatement -> Bind) | `semantic_arena.rs:4044-4061` |
| `walk_ast_expression` (Return/Assign/StructField) | `semantic_arena.rs:4137` |
| `maybe_record_move_fact_ast` | `semantic_arena.rs:4230` |
| `root_symbol_of_place_ast` (recurses FieldAccess) | `semantic_arena.rs:4312` |
| `move_fact_for_span` | `semantic_arena.rs:4037` |
| `lower_consuming_expression` (doc) | `ast_to_mir.rs:2040-2050` |
| `lower_consuming_expression` (impl, Identifier-only) | `ast_to_mir.rs:2051-2107` |
| `MirMoveRecord` emission (only site) | `ast_to_mir.rs:2094` |
| `lower_variable` call site | `ast_to_mir.rs:2264` |
| `lower_field_access` | `ast_to_mir.rs:4146-4299` |
| un-move comment / code | `ast_to_mir.rs:4216-4228` |
| always-Copy return | `ast_to_mir.rs:4294-4298` |
| F-PMF2 field-store fix (template) | `ast_to_mir.rs:5149-5179` |
| `lower_struct_literal` | `ast_to_mir.rs:3853` |
| `nll::insert_automatic_drops` | `ast_to_mir.rs:592` |
| `drop_elaboration::elaborate_drops` | `ast_to_mir.rs:595` |
| `borrow_check::borrow_check` | `ast_to_mir.rs:624` |
| `optimize_mir_maintaining_records` call | `ast_to_mir.rs:6879` |
| `collect_init_states` FieldAccess rule | `drop_elaboration.rs:606-613` |
| MoveData-derived field moves | `drop_elaboration.rs:632-648` |
| `mark_field_moved` | `drop_elaboration.rs:709-712` |
| `Open` expansion field skip | `drop_elaboration.rs:798-810` |
| `MoveData::build_from_mir` | `move_tracking.rs:104-155` |
| `Block` id assignment | `mir.rs:861-863` |
| OGA-UAM false-Copy rule | `ownership_gate.rs:1870-1892` |
| OGA-MOVE false-Copy rule | `ownership_gate.rs:2212` |
| OGA-DROP missing-drop rule | `ownership_gate.rs:2945-2978` |
| UAM same-field-read test | `ownership_gate.rs:6855` |
| UAM disjoint-field test | `ownership_gate.rs:6904` |
