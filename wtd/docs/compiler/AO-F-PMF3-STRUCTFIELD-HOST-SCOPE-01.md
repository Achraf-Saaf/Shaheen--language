# AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01

Status: DECISION PREPARED, AWAITING OWNER AUTHORIZATION. This document makes no
source change. It presents the evidence and a recommendation for the one
remaining F-PMF3 decision: whether to authorize **option 3** (serve the
`StructField` host) or to formally amend the F-PMF3 acceptance criteria
(`AO-F-PMF3-SEMANTIC-ADJUDICATION-01.md` section 12, item 1, referred to below as
"the acceptance criteria") to exclude cases H and I.

---

## 1. The decision

F-PMF3 fixed the projection-read transfer hosts **Bind / Assign / Return**. The
fourth host named by the authority and by the lowerer's own contract,
**StructField** (the value fed to a struct-literal field), was explicitly not
authorized and remains unfixed. Two fixtures exercise it:

| Case | Fixture | Source shape | Current verdict |
|---|---|---|---|
| H | `structfield_ident` | `var s = ".."; var k = M { a: s }` | Reject |
| I | `structfield_fld` | `var k2 = K { a: n.field }` | Reject |

The acceptance criteria require H and I to change from Reject. Meeting them
requires **option 3**: route struct-literal field values through
`lower_consuming_expression` so a fact-carrying value is served (a carrier move
record plus a `Move` operand), exactly as the other three hosts now are.

`AO-F-PMF3-REMEDIATION-01.md` section 5.2 records that the package does not meet
the acceptance criteria on H/I because option 3 was not authorized; section 8
item 2 leaves it for an owner decision. This document supplies that decision.

---

## 2. Current evidence (post-LICM-fix binary)

Binary `A:\opencode_tmp\shahin_t2\debug\shahin.exe`
(`SHA256 = 0658FEC2BA9E3E9B237B64C02DD9CAD2D04E2D6A1C12B34DE1238F4484C82679`),
default path, `--dump-gate-report --dump-gate-records`:

Case H (`structfield_ident`):

```
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-UAM  status=Failed  ... 1 false-Copy(s); 0 evidence gap(s)
[GATE-OBL] code=OGA-MOVE status=Failed  ... 1 false-Copy(s); 0 evidence gap(s)
[GATE-OBL] code=OGA-DROP status=Satisfied (2 drop site(s) verified)
[GATE-DIAG] [OGA-UAM-FALSE-COPY] canonical move fact #FactId(0)
            (node NodeId(0), class StructField) has NO carrier move record
[GATE-REC] locals=2 drop_records=2 move_records=0
```

Case I (`structfield_fld`):

```
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-UAM  status=Failed  ... 1 false-Copy(s)
[GATE-OBL] code=OGA-MOVE status=Failed  ... 1 false-Copy(s)
[GATE-OBL] code=OGA-DROP status=Failed  ... missing drop: local 0 (type id 17,
            registered is_drop) is dropped NOWHERE and moved NOWHERE
[GATE-DIAG] [OGA-UAM-FALSE-COPY] ... class StructField ... NO carrier move record
[GATE-REC] locals=3 drop_records=2 move_records=0
```

Both are false-Copy / false-Reject of legal programs of the same class as the
Bind case the owner already declared a partial move. Case I additionally shows
the drop-schedule degradation (missing-drop) that the carrier gap produces.

Captures: `A:\opencode_tmp\pmf3\p3_OPT_structfield_{ident,fld}.{out,err}`.

---

## 3. Why the semantic question is already answered

The decision "is a non-Copy value in a struct-literal field a consuming
transfer?" is not new; it was already answered in the owner's favour by the
authority and by the lowerer's own contract:

- **Authority records it as a transfer.** `walk_ast_expression` handles
  `Node::StructLiteral` (`semantic_arena.rs:3881-3892`) by calling
  `maybe_record_move_fact(..., MoveTransferClass::StructField, value, host)` for
  **every** field value. Facts are keyed by the value expression's span, so a
  bare identifier or a `FieldAccess` value is directly serviceable by
  `move_fact_for_span`. The H/I diagnostics show exactly this: `class
  StructField`.
- **The lowerer documents it as a consuming host.** `lower_consuming_expression`
  (`ast_to_mir.rs:2040-2050`) says verbatim that it covers "binding, assignment,
  **struct-field value**, return value" and that it emits the canonical Move for
  "EVERY fact-carrying consuming use". The implementation delivers only the
  `Identifier` / `FieldAccess` sub-cases, and `lower_struct_literal` does not
  call it at all.
- **The rejected alternative stays rejected.** The adjudication (section 10)
  weighed "by-value copy" and rejected it: it would contradict the authority
  materializer, the drop elaborator (twice), the `lower_field_access` comment, and
  two gate tests, and would create double-ownership. Nothing in this evidence has
  changed.

So option 3 does not decide a new semantic question; it applies the
already-decided one ("a non-Copy transfer in a consuming position is a partial
move") to the fourth host the authority already classifies as a consuming host.

---

## 4. Option A (recommended): authorize option 3

### 4.1 The change

Single site: `lower_struct_literal`, `src/ast_to_mir.rs:4042-4049`. Replace the
plain read with the consuming door:

```rust
// Lower field values through the consuming door so a fact-carrying value
// (identifier or projected field) is served by a carrier move record, matching
// the Bind/Assign/Return hosts.
for field in &struct_expr.fields {
    let (field_op, new_block) =
        self.lower_consuming_expression(field.value.as_ref(), mir, current_block, false);
    current_block = new_block;
    field_values.push((field.name.value.clone(), field_op));
}
```

Nothing else needs to change, because the machinery already exists:

- `lower_consuming_expression` already flips `Identifier` sources and, since
  R-full, handles `FieldAccess` sources via the `projected_move_place` pre-check
  (`ast_to_mir.rs:2070-2095`).
- `MoveData::build_from_mir` already records `Move` operands inside
  `Rvalue::StructConstruct` (`move_tracking.rs:146-153`), with an existing test
  ("StructConstruct with Move operand should mark source as moved",
  `move_tracking.rs:717-720`).
- The drop schedule already consumes those moves
  (`drop_elaboration.rs:632-648`, "Use MoveData to detect additional field-level
  moves from StructConstruct").
- The gate already scans `StructConstruct` operands (`ownership_gate.rs:814`),
  so a partially-moved base is visible to the use-after-move scan.

### 4.2 Expected effect

- **Case H**: `s` flips to `Operand::Move`; a `MirMoveRecord` (class
  `StructField`) serves the fact -> false-Copy cleared; `s` enters `moved_locals`
  so its whole-local drop is suppressed; MoveData records the field move ->
  `k` still drops. Expect `verdict=Accept`.
- **Case I**: `n.field` is served by the projection move (R-full path) ->
  false-Copy cleared and `has_move` true for local 0 -> missing-drop cleared.
  Expect `verdict=Accept`.
- **No change** for Copy-typed field values (no fact -> the door returns `Copy`,
  identical to today) or for whole-identifier/other hosts.

Both fixes are fail-closed: no fact, or an unresolvable place, falls through to
the existing behaviour.

### 4.3 Risk: a now-stale hand-built gate fixture (mechanical)

`ownership_gate.rs:7528-7569` documents the *current* Path B shipping shape for
`M { a: s }` as "the moved Str consumed by `Operand::Copy` inside
`StructConstruct`, with ZERO `MirMoveRecords` and ZERO `Operand::Move`s"
(`pathb_struct_field_move_mir`). After option 3 the shipping shape is a `Move`
plus one record, so that fixture's **premise comments** become stale. The fixture
and its two tests (`path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied`,
`materialized_move_carrier_positive_control_still_authoritative`) test the
`materialized` discriminator with hand-built MIR, so they will still pass; only
the descriptive comments need a mechanical update. This is a doc/test-comment
change, not a semantic one, and is included in the scope.

> UPDATE: this section missed one consequence. Besides the descriptive comments,
> option 3 also invalidates the REAL-pipeline test
> `path_b_ast_materializes_real_struct_field_move_and_rejects_unrepresented_transfer`,
> whose assertion pinned the pre-fix defect (`OGA-MOVE != Satisfied` / `Reject`).
> It was the only lib-test consequence of option 3; with owner authorization it
> was renamed and reframed as the positive counterpart
> `path_b_ast_materializes_and_represents_real_struct_field_move`
> (`AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`). The two hand-built tests
> named above were unaffected, as predicted.

---

## 5. Option B: amend the acceptance criteria to exclude H/I

Formally amend `AO-F-PMF3-SEMANTIC-ADJUDICATION-01.md` section 12 item 1 to drop
H and I. Consequences:

- A real false-Reject class (non-Copy value consumed by a struct-literal field)
  remains and is rationalised away rather than fixed. Under option B the compiler
  keeps rejecting legal programs such as `var k = M { a: s }` (with `a: text`),
  which the authority's own materializer classifies as a legal transfer.
- It leaves the authority/carrier asymmetry (authority records a `StructField`
  fact; the carrier cannot serve it) permanently inconsistent, contradicting the
  lowerer's documented contract.
- Case I's drop-schedule degradation (missing-drop) also remains.

Option B is simpler (no code) but abdicates a consistency fix that the evidence
supports and that the already-made semantic decision implies.

---

## 6. Recommendation

**Authorize option 3.** It is a small, bounded, fail-closed change at one call
site; it reuses machinery that already exists and is already tested; it removes
two false-Rejects; and it resolves the last open item of the F-PMF3 acceptance
criteria. Option B would leave a known inconsistency in place.

---

## 7. Proposed acceptance criteria and verification (for the implementation package)

If authorized:

1. `structfield_ident` -> `Accept`; `structfield_fld` -> a verdict consistent
   with the contract (legal -> `Accept`).
2. No regression: `read_fld_num` (Copy field) stays `Accept`; `whole_move` /
   `ident_move_after_reinit` stay `Accept`; `read_fld_str`, `read_two_fields`,
   `ret_fld_str`, `read_fld_reinit_dest` keep their current verdicts; the
   Defect-2 set (D2-1..D2-13) is unchanged.
3. `OGA-PROV` / `OGA-BORROW` / `OGA-NLL` unaffected; `OGA-UAM` / `OGA-MOVE` /
   `OGA-DROP` improve only for H/I.
4. Shown on the default path with `--dump-gate-report` / `--dump-gate-records`,
   with and without `SHAHIN_NO_MIR_OPT`; move/drop record coordinates stay in
   sync through `optimize_mir_maintaining_records`.
5. No new lib-test failures beyond the pre-existing 28; the compiling
   integration suites unchanged.
6. The stale premise comments in `ownership_gate.rs:7528-7569` updated.
7. No change to `Accept`/`Reject`/`Unavailable` semantics, the `Unavailable` cap,
   verdict precedence, or any gate obligation/diagnostic format.

---

## 8. Scope boundaries (if authorized)

- In scope: `src/ast_to_mir.rs` (`lower_struct_literal` only), plus the
  mechanical comment update in `src/ownership_gate.rs`.
- Out of scope: the call-argument host (case J), non-consuming field reads, the
  `--arena` path, and any change to the drop contract.
- No git mutation.

---

## 9. Non-claims

- This document changes no source, test, spec, or gate policy, and made no git
  mutation.
- It does not assert option 3 is the only possible remediation for H/I; it
  records the smallest one consistent with the existing components.
- It does not adjudicate case J (call arguments) or non-consuming reads.
- The expected verdicts in section 4.2 are predictions to be verified by the
  implementation package, not results.
