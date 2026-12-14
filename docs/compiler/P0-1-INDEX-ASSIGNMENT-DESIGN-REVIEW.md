# P0-1-INDEX-ASSIGNMENT-DESIGN-REVIEW-01

**Work package:** P0-1 — Fail-Closed Index Assignment (design review only)
**Type:** READ-ONLY design review. No source change. No test/golden change. No ownership-contract change. No Arena change. No Git mutation.
**Status:** DELIVERED — investigation closed; implementation NOT authorized by this directive.
**Branch:** `milestone/i9.3`
**HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
**Date:** 2026-11-01

> **ملخص عربي:** التأكيد النهائي أن `م[0].اسم = "ب"` لا يُخزَّن، وأن السبب ليس دالة واحدة ولا مسارًا واحدًا،
> بل **ثلاث آليات مختلفة** تشترك في جذر واحد: طبقة التعبيرات لا تملك مسار *قيمة مكانية* (lvalue place)
> للفهرسة، وكل قراءة للفهرسة/الحقل تُنتج **نسخة مالكة مستنسخة** لا تحتفظ بهوية التخزين. أضف إلى ذلك أن
> MIR يملك `Projection::Index` **اسمًا فقط**: لا منتج له في ASL→MIR، ولا مستهلك في الخلفية أو تحليل Drop،
> وأن `--force` يتجاوز تشخيصات MIR. التوصية: **رفض مغلق (fail-closed) غير قابل للتجاوز** لكل هدف إسناد
> غير قابل لإثبات أنه مكان مستقر، مع حارس دفاع في الخلفية، ثم إكمال المدعوم عبر **مسار مرجعي وقت التشغيل**
> (غير مُستنسخ) بدل إدخال `Projection::Index` الخام. لا تنفيذ قبل الموافقة.

---

## 0. Preflight and evidence discipline

### 0.1 Read-only statement

This package performed:

- read-only source inspection (`Read`/`Grep`) of the compiler crate;
- read-only Git queries (`rev-parse`, `status --porcelain`);
- execution of the already-built `target/debug/shahin.exe` on scratch programs under `.temp/p01/`;
- creation of scratch probes and their captured outputs under `.temp/p01/` (untracked);
- creation of this document.

It did **not**: edit any `src/` file, test, golden, ownership contract, Arena path, Rust reference tree, or
runtime source; run any Git write command; clean/move/delete any file; start P1; or change any project asset.

The working tree already contained substantial pre-existing modifications before this package began. Those were
neither created nor altered here. `.temp/p01/` is scratch evidence, not a deliverable of the compiler.

### 0.2 Evidence categories (mandatory separation)

| Category | What this package has |
|---|---|
| **Source Evidence** | Exact file + line anchors for every claimed code path (sections 2, 3, 5). |
| **Test Evidence** | **None added.** No unit/integration/golden test was authored or changed. Probe programs are runtime experiments, not tests. |
| **Build Evidence** | The compiler binary used is the pre-existing `target/debug/shahin.exe`; no rebuild was performed for this review. |
| **Runtime Evidence** | Captured program outputs and exit codes in `.temp/p01/*.out`, with `SHAHIN_NO_MIR_OPT=1` A/B where recorded. |
| **Integration Evidence** | The experimental Arena path already hard-rejects indexing (`AO-ARENA-INDEX`); the shipping legacy path is the affected one. No CI run was performed. |

### 0.3 Reproducibility

All probes are plain `.wtd` files in `.temp/p01/`. Each claim in sections 3–5 is tagged with the probe name and,
where relevant, the MIR/IR region of its captured output. No claim rests on a single unit test; every silent-loss
claim has a runtime observation plus a MIR or IR trace.

### 0.4 Exclusions honored

No source change; no test/golden change; no ownership-contract change; no Arena change; no Git operation;
no cleanup/move/delete; no P1; no "Production Ready" claim.

---

## 1. Verdict

**The defect is confirmed, and it is broader than a missing `if let IndexExpression` arm.**

There are **three distinct mechanisms**, plus one shared architectural root cause:

1. **Dead-temporary store (Mechanism A).** For a field path that crosses an index
   (`م[0].اسم = v`, `م[0].موقع.مدينه = v`), lvalue resolution returns `None`; the generic assignment path
   lowers the left side as an ordinary *read* into a temporary and stores the right side into that temporary.
   The container is never touched.
2. **Storage-identity loss (Mechanism B).** For an index rooted at a non-local place
   (`س.عناصر[0] = v`, `م[0][0] = v`), the top-level indexed-store branch does run, but it obtains the base by an
   **owning value read**. Reading an array-typed element or field deep-clones the handle, so the runtime
   `shahin_array_set[_owned]` mutates a **clone**, not the original container.
3. **Non-place target accepted (Mechanism C).** For a target that is not a place at all
   (`صانع()[0] = v`, `صانع().اسم = v`, and a string base `ن[0] = v`), the compiler either mutates a short-lived
   temporary or falls through to the dead-temporary path. It exits `0` and reports nothing.

**Shared root cause:** the AST→MIR expression layer has **no non-owning, address-preserving path to an
indexed location**. Indexed reads are runtime calls that return *owned copies* (deep clones for owned element
types). There is therefore no stable storage identity to store into. Adding `Projection::Index` alone would not
fix this: MIR's `Projection::Index` exists only as a data-shape/display/Polonius form with **no producer and no
consumer**; the backend would turn it into invalid LLVM via `place_to_string`, and Drop elaboration ignores it.

**Recommended architecture (section 6):**

- **P0-a (immediate, smallest correct):** reject every assignment target that cannot be proven to be a stable
  place, using a **fatal diagnostic that `--force` cannot bypass**, plus a defense-in-depth hard `backend_error`
  for any non-Field/non-Deref place reaching `generate_assign_ir`.
- **P0-b (separately authorized completion):** implement indexed lvalues through a **runtime-mediated reference
  path** — non-cloning runtime accessors returning the element/field address, then a pointer-mediated store —
  with container-owned `Drop` semantics. Do **not** use raw `Projection::Index` as the completion mechanism.

No silent loss may remain accepted after P0-a. The currently "working" subset is accidental, not designed.

---

## 2. Root cause with exact source locations

### 2.1 Mechanism A — the indexed field path never resolves to a place

`resolve_lvalue_place` understands exactly three forms: a bare identifier, `*expr` / `DereferenceExpression`,
and `FieldAccess` chains rooted at one of those. It has **no `IndexExpression` arm**:

- `src/ast_to_mir.rs:5400–5450` — `resolve_lvalue_place`.
- `src/ast_to_mir.rs:5423` — after the identifier/deref arms, the function requires a `FieldAccess` via
  `downcast_ref::<FieldAccess>()?`; an `IndexExpression` reaches this line and returns `None`.
- The `FieldAccess` arm recurses on its object (`5424`) and then requires `ShahinType::Struct` (`5433`). If the
  object chain contains an index, the recursion already failed at `5423`.

The assignment lowering then behaves as follows for `م[0].اسم = "ب"`:

- `src/ast_to_mir.rs:6754` — `infix.operator == "="` and left is `FieldAccess`.
- `src/ast_to_mir.rs:6763` — the object is not an `Identifier`, so the branch calls
  `resolve_lvalue_place(infix.left, …)`.
- It returns `None` (section above), the `if let Some(...)` at `6764` does not fire, and the code continues.
- `src/ast_to_mir.rs:6861` — **generic fall-through**: `let (left_op, b1) = self.lower_expression(infix.left, …)`.
- `src/ast_to_mir.rs:6868` — the right side is lowered with `lower_consuming_expression` (can record a move).
- `src/ast_to_mir.rs:6875` — the fall-through matches `Operand::Copy(_, dest_place)`; `dest_place` is the
  **temporary produced by the read of the left side**.
- `src/ast_to_mir.rs:7075–7078` — `Instruction::Assign(dest_place, Rvalue::Use(…, right_op))` stores the value
  into that temporary. The temporary is dead after the statement.

**MIR evidence (shipping path, `.temp/p01/p_core.before.mir`, block 6, lines 476–530):**

```
BasicBlock { id: 6, instructions: [
  Assign(Local{6}, FieldAccess { object: Copy(Ty17, Local{5}), field: "اسم" }),
  Drop(Local{6}, 0),
  Assign(Local{6}, Use(Ty7, Constant(String("ب")))),
  StorageLive(7),
], terminator: Call(shahin_array_get(Local{0}, 0) -> Local{7}) }
```

`Local{5}` is itself the result of `shahin_array_get` (the read of `م[0]`); `Local{6}` receives the field read,
is dropped, then is overwritten with `"ب"`. The array local `Local{0}` never receives a store. This is the
literal "write into a dead temporary" mechanism, not an inference.

**Runtime confirmation:** `.temp/p01/p_core.noopt.out` (and the optimized `.dump.out`) prints
`أ` / `أ` / `2` — the `م[0].اسم = "ب"` and `م[1].عمر = 9` assignments both had no effect.

### 2.2 Mechanism B — the base read destroys storage identity

The top-level indexed-store branch exists and is reached when the assignment's immediate left node is an
`IndexExpression`:

- `src/ast_to_mir.rs:6823–6859` — comment plus branch.
- `src/ast_to_mir.rs:6834` — **`let (base_op, b1) = self.lower_expression(index_expr.left, …)`**: the base is
  obtained by an ordinary expression read.
- `src/ast_to_mir.rs:6836–6839` — the branch applies only if the base operand's type maps to
  `ShahinType::Array(_, _)`.
- `src/ast_to_mir.rs:6841` — the value is lowered with `lower_expression` (copy semantics, not consuming).
- `src/ast_to_mir.rs:6844–6854` — a `Terminator::Call` to `shahin_array_set(base, index, value)`.

The problem is what `lower_expression` returns for the base:

- **Array-typed field read:** the backend deep-clones owned field values. The array read/clone emission is in
  `src/mir_to_ir.rs` around the field-read lowering (`Rvalue::FieldAccess` at `5529+`) using
  `emit_clone_owned_value_inner` (`3747–3833`) and `emit_array_deep_clone` (`3845–4027`).
- **Indexed read of an Array-typed element:** `src/mir_to_ir.rs:7085–7117` — an explicit deep clone
  (`array_clone_target`) because "the destination and the array two owners of one descriptor".
- **The indexed read itself** returns an owned duplicate by design: `src/ast_to_mir.rs:4980–5052`
  (`shahin_array_get` call, `5051` returns `Operand::Copy(elem_type_id, elem_place)`).

**IR evidence — `س.عناصر[0] = "ب"` (`.temp/p01/p_field_array.noopt.out`):**

- `block_2` (lines 194–236): loads the struct field's array handle (`%14`), stores it to a temp (`%2`), then
  **clones the array** (`array_clone_alloc_18`, 205–230: `shahin_array_new_typed`, `shahin_array_copy_in`,
  `shahin_strdup` per element), then calls
  `shahin_array_set_owned(i8* %32, i64 0, i8* %strdup_arg_2)` at line 235 **on the clone**.
- `block_3` re-reads the struct field, clones it again (245–270), reads index 0 and prints `أ`.

The original container is untouched; the mutation is applied to a clone that is then discarded. Output:
`أ`.

**IR evidence — `م[0][0] = "ب"` (`.temp/p01/p_nested_index.noopt.out`):** `array_clone_alloc_25`
(208–233) clones the inner array, and `shahin_array_set(i8* %19, i64 0, i8* %39)` at line 270 stores into the
clone. Output: `أ` / `ج`.

Note the intent documented in `src/ast_to_mir.rs:6823–6831`: the runtime store is meant to duplicate a value
that "comes from a place" so source and element never share one allocation. That ownership rule is correct for
the *value*; the defect is that the *base* was duplicated too, destroying the destination.

### 2.3 Mechanism C — targets that are not places are accepted

- `src/ast_to_mir.rs:6823` branch applies to a call-result base too; `shahin_array_set` is emitted on the
  temporary array handle. The temporary is then dropped; the program continues.
  Probe `.temp/p01/p_call_base.wtd` (`صانع()[0] = "ب"`) compiles (`rc=0`) and prints `أ` then `تم`.
- A field target whose root is a call (`صانع().اسم = "ب"`) takes the `FieldAccess` branch, fails lvalue
  resolution, and falls through to the dead-temporary path (same as Mechanism A).
- A string base (`ن[0] = "ب"`) does not satisfy the `ShahinType::Array` guard at `6836`, so it falls through to
  the generic path. Probe `.temp/p01/p_string_index_write.wtd` compiles (`rc=0`) and prints `أب` — the write is
  silently discarded.

The generic fall-through has no "the left side is not a place" guard, so any future expression form without a
place lowering will repeat this failure. The correction must therefore be stated as an **invariant over all
assignment targets**, not as an index-only special case.

### 2.4 Adjacent silent forms (same family; out of P0 scope, tracked)

| Form | Probe | Observed | Note |
|---|---|---|---|
| Out-of-bounds element store | `p_oob.wtd` | prints `كتب` then empty; `rc=0` | `shahin_array_set` (runtime.c:986–995) silently returns on invalid index |
| Out-of-bounds read | `p_oob.wtd` | empty line | `shahin_array_get` returns NULL (runtime.c:975–984) |
| String index read | `p_string_index_read.wtd` | empty line | index read lowered as a runtime call on a non-array base |
| Whole-element store, plain local base | `p_direct_str.wtd`, `p_direct_num.wtd`, `p_whole_elem.wtd`, `p_annotated.wtd` | `ب`, `9`, `ب/ج`, `أ/ج` | Runtime-correct; see section 6 for disposition |
| Compound assignment | `p_compound.wtd` | `E20003` type error, `rc=1` | No silent path observed |
| Parameter callee field-store | `p_param.wtd` | `E30003` ×2, rejected before MIR | False reject caused by cross-function move state (section 4, Q5) |

---

## 3. Execution trace (end-to-end)

### 3.1 `م[0].اسم = "ب"` (Mechanism A)

1. Semantic phase: `م[0]` and `.اسم` are analyzed as reads; the identifier `م` is checked for moved/borrowed
   state (`src/semantic/mod.rs:5605+`, `5657–5667`); non-Identifier left sides are analyzed as reads at
   `src/semantic/mod.rs:6007–6014`.
2. Lowering: `lower_infix_expression` → FieldAccess branch (`6754`) → `resolve_lvalue_place` returns `None` →
   generic fall-through (`6861`) → dead-temp `Assign` (`7075–7078`).
3. MIR: block 6 of `p_core.before.mir` (see 2.1).
4. Backend: emits a field read + string store into the temporary local; the array store is never emitted.
5. Ownership gate: sees a balanced assignment chain and accepts.
6. Runtime: prints the original value. `rc=0`.

### 3.2 `س.عناصر[0] = "ب"` (Mechanism B)

1. Branch `6823` fires (left is `IndexExpression`, base type is `Array`).
2. Base `س.عناصر` is lowered by `lower_expression` (`6834`); the field read clones the array handle.
3. MIR contains a call `shahin_array_set(clone, 0, value)`.
4. Backend, per its array-store ownership rules (`src/mir_to_ir.rs:6606–6735`), duplicates a string value from
   a place (`strdup`, `6691`) and uses `shahin_array_set_owned`; it also releases the previous slot value.
5. All of that is applied to the clone. The original array still owns the old element.
6. Runtime prints the original value. `rc=0`.

### 3.3 `م[0][0] = "ب"` (Mechanism B, nested)

Same as 3.2 with the outer base `م[0]` being an Array-typed element read; the read path deep-clones
(`mir_to_ir.rs:7085–7117`), so `shahin_array_set` at IR line 270 targets the clone.

### 3.4 A/B under optimizer control

Recorded default (`--dump-before`, optimizer on) and `SHAHIN_NO_MIR_OPT=1` runs agree:

| Probe | Optimizer on | Optimizer off |
|---|---|---|
| `p_core` | `أ / أ / 2` | `أ / أ / 2` |
| `p_nested_index` | `أ / ج` | `أ / ج` |
| `p_field_array` | `أ` | `أ` |
| `p_nested_struct` | `س / س` | `س / س` |

The silent loss is a front-end/lowering property, not an optimizer artifact.

---

## 4. Answers to Q1–Q7

### Q1 — Where is the indexed lvalue lost?

At **two independent points**:

- `resolve_lvalue_place` (`ast_to_mir.rs:5400–5450`) has no `IndexExpression` arm; it returns `None` at `5423`.
  This loses field-through-index and any index mixed into a field chain.
- The top-level indexed-store branch (`6823–6859`) preserves syntax but not identity: it reads the base as an
  owned value (`6834`), and the read path deep-clones array handles for array-typed elements/fields
  (`mir_to_ir.rs:5529+`, `7085–7117`). The store then targets a clone.
- The generic fall-through (`6861–6887`, store at `7075–7078`) accepts the read temporary as a destination.

### Q2 — Does it affect all indexed assignments or only field-through-index?

Neither; correctness is **accidental** and depends on whether the base expression preserves storage identity:

| Shape | Current behavior | Evidence |
|---|---|---|
| `م[i] = v` where `م` is a plain local array | Correct (copy-store) | `p_direct_str` → `ب`; `p_direct_num` → `9`; `p_whole_elem` → `ب`/`ج` |
| `م[i] = v` annotated plain local | Correct | `p_annotated` whole-element step → `ج` |
| `س.f[i] = v` (field base) | **Silent no-op** | `p_field_array` → `أ` |
| `م[i].f = v` (field through index) | **Silent no-op** | `p_core`, `p_annotated`, `p_loop` → original value |
| `م[i].f.g = v` (nested field through index) | **Silent no-op** | `p_nested_struct` → `س / س` |
| `س.f[i].g = v` | **Silent no-op** | `p_three_level` → `أ / أ` |
| `م[i][j] = v` (index through index) | **Silent no-op** | `p_nested_index` → `أ / ج` |
| `call()[i] = v` | Silent mutation of temporary, discarded | `p_call_base` → `أ`, `تم`, `rc=0` |
| `text[i] = v` | Silent no-op | `p_string_index_write` → `أب`, `rc=0` |
| `م[i] = v` out of bounds | Silently ignored | `p_oob` → `كتب` + empty |

### Q3 — Can MIR represent the operation?

**Only nominally.** `Projection::Index(LocalId)` exists in the data model (`src/mir.rs:47–51`) and has a
display form (`src/mir.rs:2396`) and Polonius compatibility rules (`src/polonius.rs:533–536`), but:

- No AST→MIR producer emits it (`resolve_lvalue_place` has no arm).
- `generate_assign_ir` handles only all-`Field` projections (`mir_to_ir.rs:4431–4440`) and `Deref`
  (`4456–4507`); any other projection falls through to `place_to_string` (`4509`), which prints
  `%N.[Index(LocalId(k))]` (`7842–7853`) — not valid LLVM.
- Drop elaboration understands only empty / single-`Field` destinations (`drop_elaboration.rs:431–484`);
  a projected drop with any other projection is handled conservatively at `1310–1382`, and an element write is
  invisible to init tracking.
- The backend's projected `Drop` path resolves only field paths (`mir_to_ir.rs:2152–2221`); an `Index`
  projection would produce `backend_error` ("unsupported projected drop").

So the MIR type can *spell* the operation, but no subsystem implements its semantics. Introducing it as the
P0 fix would require simultaneous backend, Drop, gate, optimizer and borrow-rule work.

### Q4 — Does the backend preserve storage identity?

**No, twice over:**

- The read that produces the base is an owning read. Array-typed fields and array-typed elements are
  deep-cloned (`mir_to_ir.rs:5529+`, `7085–7117`, `3747–4027`), and indexed reads return owned copies
  (`ast_to_mir.rs:4980–5052`).
- The store API itself is value-based (`shahin_array_set` / `_owned`, `runtime.c:986–995`, `1150–1164`); it
  mutates the descriptor it is handed. Handed a clone, it mutates the clone.

The runtime does expose a pointer primitive, `shahin_array_element_ptr` (`runtime.c:961–966`), but the
shipping lowerer never uses it for assignments. This primitive is the natural foundation for the completion
design in section 6.3.

### Q5 — Ownership / borrow / init / Drop implications

- **Double ownership is currently avoided, not because the path is right, but because the temporary is
  dropped and overwritten.** MIR block 6 shows `Drop(Local6)` immediately before `Assign(Local6, "ب")`.
  The chain is balanced, which is exactly why the gate cannot detect the semantic loss.
- **The right-hand side is lowered as consuming in the fall-through** (`ast_to_mir.rs:6868`). A binding used
  as the RHS therefore records a move that never reaches a real destination:
  - `p_binding_rhs.wtd` (binding read afterwards): gate `REJECT [OGA-UAM-USE]` at `Local 2`, reported as a
    use-after-move — a **misleading rejection**, not a correct safety report.
  - `p_silent_move_loss.wtd` (binding not read afterwards): no diagnostic; the binding is silently consumed
    and its value lost. Runtime prints the unchanged element `أ`.
- **The top-level indexed-store branch uses copy semantics for the RHS** (`6841`, `lower_expression`), and the
  backend duplicates strings / clones array handles (`mir_to_ir.rs:6606–6735`). Container element assignment
  is therefore a *copying store*, not a move, while binding assignment is a move. This contract divergence is
  undocumented and matters for the completion design.
- **Borrow conflicts are undetectable** for indexed lvalues: the lvalue is lowered as a value read, not as a
  borrow of the base place. `&م` + `م[0].f = v` cannot be reported as a conflict.
- **Init tracking has no element granularity.** `drop_elaboration.rs` tracks whole locals and single fields
  only; an element write would not re-initialize anything. Conversely, a whole-container drop still owns all
  elements (the container-owned invariant), so element overwrites must release the old value at store time —
  which the whole-element path does (`set_owned`, box-slot release, array-slot release), but the
  field-through-index path never does because it never emits a store.
- **`--force` boundary.** MIR diagnostics exit only when `!use_force` (`main.rs:1929`); backend errors exit
  unconditionally (`main.rs:2277–2288`). Therefore a fail-closed correction cannot be delivered through the
  existing MIR diagnostic channel alone.
- **Parameter false reject (`p_param.wtd`).** The callee `عدل_مصفوفه(م: مصفوفة<شخصيه>) { م[0].اسم = "ب"; }`
  is rejected with `E30003` for both `م` and `ن`, pointing at the callee's assignment line while naming
  caller-side bindings. The semantic ownership map is keyed by identifier name across the whole program
  (`semantic/mod.rs:2596–2610`), and the caller's by-value pass records a move
  (`p_param.full.out` lines 77/79). The callee's parameter use then looks moved. This is a **separate defect
  in move-fact scoping**, but it preempts any lowering check and must be ordered/handled so the new rejection
  is not masked by a misleading `E30003`.

### Q6 — Other silent-lowering paths with the same pattern

The pattern is "an assignment whose left side cannot be proven to be a place is lowered as a read and then
written locally." Confirmed instances:

1. Field through index (all depths) — section 2.1.
2. Index through index, and any index rooted at an array-typed field/element — section 2.2.
3. Call/literal result as assignment target (`p_call_base`; `صانع().اسم = v` path) — section 2.3.
4. String or other non-array index target (`p_string_index_write`) — section 2.3.
5. Whole-element stores on a plain local base *work* but only because the identifier read returns the same
   handle; this is a carve-out by accident, not by contract.

Adjacent fail-open readings (not assignment, but same family): string index read returns empty
(`p_string_index_read`), out-of-bounds read/write silently ignored (`p_oob`,
`runtime.c:975–995`). These are outside P0-1 but must remain visible in the risk register.

The guard must therefore be generic: **an assignment target must be a place**, with an explicit, evidence-
backed carve-out list — never a blacklist of syntax shapes.

### Q7 — Smallest architecturally correct correction

**Fail-closed rejection at the semantic/lowering boundary + defense-in-depth in the backend** (P0-a), followed
by a separately authorized completion via runtime-mediated element lvalues (P0-b). Rejection is the smallest
change that removes every silent-loss path without pretending to support indexed places. Full
`Projection::Index` lowering is not "small": it requires a stable-address contract that the heap-container
runtime does not currently offer, plus backend, Drop, borrow and optimizer semantics.

---

## 5. Design alternatives

### Alternative 1 — Full indexed-place lowering (`Projection::Index` end-to-end)

**Shape:** add an `IndexExpression` arm to `resolve_lvalue_place`; push `Projection::Index`; teach
`generate_assign_ir` to compute an element address; teach Drop elaboration init state for elements; teach the
gate and optimizer; define borrow rules for element places.

**Correctness:** potentially complete, but it requires a stable address for an element. Arrays are runtime
`ShahinArray` values, elements may be inline or heap-boxed, and a stored index cannot be assumed stable across
container operations. The backend would also need to handle bounds (trap vs reject) and aliasing through the
container descriptor.

**Compatibility:** enables all forms; no rejection. Highest risk of producing a *new* class of silent
miscompiles while the subsystems are completed in stages. Drop of an `Index` place is currently a hard error,
so a partial implementation is not fail-closed.

**Scope:** front-end place resolution, MIR, backend, Drop, gate, borrow checker, optimizer, runtime ABI.
**Verdict:** **not recommended** as the P0 fix.

### Alternative 2 — Explicit fail-closed rejection of unsupported indexed assignments

**Shape:** detect at the assignment site that the target is index-rooted (or, more generally, not a provable
place), emit a **fatal** diagnostic that `--force` cannot bypass, and emit no code for the statement.
Defense-in-depth: `generate_assign_ir` returns a hard `backend_error` for any place whose projections are not
all-`Field` or a single `Deref`.

**Correctness:** removes all silent loss; never produces wrong runtime behavior. Cannot be bypassed
(`backend_error` path is already unconditional at `main.rs:2277–2288`; the diagnostic needs a new fatal
channel).

**Compatibility:** rejects forms that currently "work" (plain-local whole-element store) if rejection is
uniform. If a carve-out is kept, compatibility is preserved but the boundary must be documented and tested.

**Scope:** small — semantic check + diagnostic severity + main gating + backend guard + tests.
**Risks:** corpus/golden churn; possible double reporting with `E30003`; rejection must not be maskable by
`--force`.
**Verdict:** **recommended for P0-a**, with the carve-out decision stated in 6.1.

### Alternative 3 — Staged: safe rejection boundary, then complete support

**Shape:** P0-a as Alternative 2 (stop the bleeding, fail-closed), P0-b completes support behind the same
user-facing syntax.

**Correctness:** monotonic improvement; every stage is independently safe. The rejection boundary is a
contract that can be tested; completion flips individual shapes only when each has runtime + ownership
evidence.

**Compatibility:** temporary regression for rejected shapes, restored at completion.
**Scope:** P0-a small; P0-b medium (runtime ABI + lowering + ownership contract + Drop model).
**Verdict:** **recommended overall architecture.** Completion mechanism in 6.3.

### Alternative 4 (evaluated within completion) — raw `Projection::Index` again

Same as Alternative 1, considered only as the P0-b implementation. Rejected in favor of the runtime-mediated
path because:
- MIR places are alloca-based; element storage inside a runtime heap container has no `alloca` identity.
- Heap-boxed elements require an extra indirection that a `Field`-only GEP model cannot express.
- `Projection::Index` would force simultaneous changes in Drop/gate/optimizer to avoid new fail-open paths.
- The runtime already exposes `shahin_array_element_ptr`, a natural, testable primitive.

---

## 6. Recommended architecture

### 6.1 P0-a — Fail-closed assignment-target invariant

**Invariant:** *An assignment target must be a place whose storage identity the compiler can prove; otherwise
compilation fails with a fatal, non-overridable diagnostic.*

Proposed rejection boundary (ordered by evidence):

| ID | Target shape | Disposition |
|---|---|---|
| R1 | `a[i].f`, `a[i].f.g` (field path crossing an index) | **Reject** |
| R2 | `a[i][j]` (index rooted at an index) | **Reject** |
| R3 | `base[i]` where `base` is not a plain identifier bound to an array local (field, call, literal, index) | **Reject** |
| R4 | `base[i]` where the base type is not `Array` (string, scalar, etc.) | **Reject** |
| R5 | Any assignment target that is neither an identifier, a field path rooted at a place, a dereference, nor the R0 carve-out | **Reject** |
| R0 | `local[i] = value` where `local` is a plain identifier bound to an `Array` local | **Carve-out** (see below) |

**R0 disposition.** Runtime evidence shows it works and is balanced for strings, numbers and boxed structs
(`p_direct_str`, `p_direct_num`, `p_whole_elem`, `p_annotated`), including release of the replaced slot. It is
a coherent **copy-store** (RHS lowered by copy, backend duplicates/clones). Keeping it preserves real programs.
However, it has not been audited against the ownership contract (move expectations, aliasing, OOB). The
implementation package must either (a) keep R0 with an explicit "container copy-store" contract and dedicated
tests, or (b) reject R0 too for uniformity and re-enable it first in P0-b. **Recommendation:** keep R0, but
bind it to a contract test set; if the audit reveals any fail-open behavior, expand rejection to R0 before
closing P0-a. This is a decision for the owner/approver, stated explicitly here.

**Where the check lives.** Prefer the semantic phase at the assignment site, because source spans are
available and the check can run **before** the left side is analyzed as a read:

- `src/semantic/mod.rs:5988` — `if operator == "="` in `analyze_infix_expression`.
- Insert the shape check after the RHS void check (`5993–6000`) and **before** the non-Identifier left-side
  read analysis (`6007–6014`). This ordering prevents the misleading `E30003` from the parameter case
  (section 4, Q5) from being reported instead of (or in addition to) the real reason.

**Non-overridable enforcement.** `--force` currently bypasses semantic errors (`main.rs:1120`) and MIR
diagnostics (`main.rs:1929`). Add a fatal channel:

- `src/diagnostic.rs` — new code (e.g. `LOWER_UNSUPPORTED_ASSIGNMENT_TARGET`) and a fatal marker/severity.
- `src/diagnostic_collector.rs` — `has_fatal()` (mirrors `has_errors()` at `89–93`).
- `src/main.rs` — exit `1` when `has_fatal()`, regardless of `use_force`, at both the semantic and MIR gates.

**Defense in depth (mandatory).** In `generate_assign_ir` (`mir_to_ir.rs:4422`), after the all-Field and
Deref handling, replace the silent `place_to_string` fallback (`4509`) for any remaining projection with a
`backend_error` ("unsupported assignment place with projection …"). This is unconditional at
`main.rs:2277–2288` and prevents any future producer from emitting invalid IR.

**Residual lowering guard.** Even with the semantic check, `ast_to_mir.rs` should not be able to construct a
dead-temp store for an unsupported target (defense against a bypassed/alternate front end). Detect at
`lower_infix_expression` before the generic fall-through (`6861`) and fail hard.

### 6.2 Why not a "small indexed-store fix"

A minimal patch that special-cases `م[0].اسم` into a runtime `set` call would still:
- deep-clone the base when it is an array element/field (Mechanism B),
- miss nested fields and index chains,
- leave strings and call bases silent,
- bypass Drop/init tracking,
- and give no ownership story for the element.

That is an incomplete workaround and is rejected by the mandate's fail-closed doctrine.

### 6.3 P0-b — Completion via runtime-mediated element lvalues (separately authorized)

**Goal:** support indexed assignment and field-through-index with the same ownership guarantees as whole-local
stores, without inventing unstable MIR places.

**Design:**

1. **Non-owning accessors in the runtime** (`src/qamar/runtime.c`):
   - `void* shahin_array_element_ref(void* array, int64_t index)` — bounds-checked, returns the slot address
     (no copy). `shahin_array_element_ptr` (`961–966`) already has the shape.
   - `void* shahin_array_element_box_ref(void* array, int64_t index)` — returns the box pointer for boxed
     elements, or NULL.
   - Field address is computed from the element/box pointer with the existing GEP logic
     (`emit_field_address`, `mir_to_ir.rs:4076+`).
   - Bounds policy: a NULL return must become a **defined runtime failure** (documented abort or checked
     error), never a silent no-op. This closes the `p_oob` fail-open behavior for the new path.

2. **Lowering:**
   - Evaluate the base as a **borrow of a place**, not an owning read. `Rvalue::Borrow` already supports
     simple locals and field-only places (`mir_to_ir.rs:4824–4887`), which covers `local` and `struct.field`.
   - For nested bases (`a[i]`, `a[i][j]`), obtain the intermediate handle via the non-cloning accessor and
     load it, rather than `shahin_array_get`.
   - Produce a pointer local and store through it with the existing `emit_pointer_store`
     (`mir_to_ir.rs:4374–4418`), using a field-aware store that:
     - duplicates a string RHS (`strdup`) and releases the previous field value,
     - boxes an aggregate RHS and releases the previous box,
     - clones an array RHS handle and releases the previous slot (same rules as
       `mir_to_ir.rs:6606–6735`).
   - Container remains the owner of every element; the store is a **container-mediated copy-store**, matching
     R0's semantics unless a separate move contract is decided.

3. **Ownership/borrow:**
   - The base is borrowed for the duration of the store; the gate sees a borrow fact, so aliasing conflicts
     become expressible.
   - The RHS source binding is never moved by a copy-store. If move semantics is later desired for
     `a[i] = binding`, it must be introduced as an explicit contract with gate facts, not by accident.

4. **Drop/init:**
   - No per-element Drop scheduling; the container owns its elements. Element overwrite releases the old value
     at store time (as in 3).
   - Init state for elements is tracked at container granularity; document this as an invariant and test
     it (write → read, overwrite, drop).
   - `Projection::Index` remains producer-less; do not activate it. The runtime-mediated path needs no MIR
     place projection.

5. **Arena path:** still rejects indexing (`arena_to_mir.rs:5733–5743`, `AO-ARENA-INDEX`). P0-b does not change
   that; the experiment remains fail-closed.

**Acceptance evidence for P0-b:** compile-time (diagnostics/verdicts) and runtime (outputs, ASAN/CRT heap
integrity, no leak reports where instrumented) on the full matrix in section 7, with optimizer on/off.

---

## 7. Test and evidence matrix

Legend: **C** = compile-time evidence (diagnostic/verdict/exit code); **R** = runtime evidence (stdout);
**M** = MIR dump; **I** = IR dump. Status is what the shipping compiler does today.

| # | Case | Today | P0-a expectation | Evidence today | P0-b expectation |
|---|---|---|---|---|---|
| 1 | `local[i] = literal` (string) | Correct `ب` | Accept (R0 carve-out) | R: `p_direct_str` | Accept + full contract tests |
| 2 | `local[i] = literal` (number) | Correct `9` | Accept (R0) | R: `p_direct_num` | Accept |
| 3 | `local[i] = struct literal` | Correct `ب` | Accept (R0) | R: `p_whole_elem` | Accept |
| 4 | `local[i] = binding` (struct) | Correct `ج` | Accept (R0) | R: `p_whole_elem` | Accept (copy-store) |
| 5 | Annotated `local[i] = struct` | Correct `ج` | Accept (R0) | R: `p_annotated` | Accept |
| 6 | `local[i].field = value` | Silent no-op (`أ`) | **Reject** | C/R/M: `p_core`, `p_annotated`, `p_loop` | Accept, runtime verifies `ب` |
| 7 | `local[i].field = binding` | Spurious reject or silent move | **Reject** (no `E30003` masking) | C: `p_binding_rhs`; R: `p_silent_move_loss` | Accept with no move of source |
| 8 | `local[i].f.g = value` (nested field) | Silent no-op (`س`) | **Reject** | R/M: `p_nested_struct` | Accept |
| 9 | `struct.field[i] = value` | Silent no-op (`أ`) | **Reject** | R/I: `p_field_array` | Accept |
| 10 | `struct.field[i].f = value` | Silent no-op (`أ`, `أ`) | **Reject** | R: `p_three_level` | Accept |
| 11 | `local[i][j] = value` | Silent no-op (`أ`, `ج`) | **Reject** | R/I: `p_nested_index` | Accept |
| 12 | `call()[i] = value` | Silent temporary mutation; `rc=0` | **Reject** | R: `p_call_base` | Reject (no place) |
| 13 | `call().field = value` | Dead temporary | **Reject** | C/S: lowering path (2.3) | Reject (no place) |
| 14 | `string[i] = value` | Silent no-op (`أب`) | **Reject** | R: `p_string_index_write` | Reject (non-array index) |
| 15 | Out-of-bounds element store | Silently ignored | Not reachable for rejected shapes; R0 still silent → **tracked** | R: `p_oob` | Defined failure (P0-b accessor) |
| 16 | Out-of-bounds read | Empty value | Out of P0; tracked | R: `p_oob` | Defined failure |
| 17 | String index read | Empty value | Out of P0; tracked | R: `p_string_index_read` | Defined behavior |
| 18 | Copy element type (`عدد`) store | Correct | Accept (R0) | R: `p_direct_num` | Accept |
| 19 | Move element type (string/struct) store | Copies stored | Accept (R0, copy-store) | R: `p_whole_elem` | Accept; move contract decided explicitly |
| 20 | Partial move of element field | Not expressible today | Reject at the assignment | S: no path | Defined by completion contract |
| 21 | Borrow conflict: `&m` + `m[i].f = v` | Undetected | Reject (unsupported target) | S: no borrow fact produced | Reject conflict via borrow fact |
| 22 | Init/Drop: write then read then drop | Read-after-write loses write | Reject | M: no element store | Container-owned; single release; no double free |
| 23 | MIR optimization on/off | Same wrong output | Same diagnostics | R: `.out` vs `.noopt.out` | Same behavior |
| 24 | Callee parameter with by-value array | Spurious `E30003` | **Reject with clear reason, no `E30003` masking** | C: `p_param.full.out` | Accept if params are borrowed; contract decided |
| 25 | Compound assignment `+=` | `E20003` type mismatch | Unchanged | C: `p_compound` | Unchanged |
| 26 | Arena path, any index | Rejected `AO-ARENA-INDEX` | Unchanged | S: `arena_to_mir.rs:5733–5743` | Unchanged |

Compile-time vs runtime separation: rows 6–14, 21–22, 24 are **compile-time contract** changes; rows 1–5,
15–20, 23, 25 are **runtime behavior** checks. P0-a is proven by diagnostics/exit codes; P0-b must add runtime
proof for every accepted shape.

---

## 8. Exact proposed file scope (for a future, separate authorization)

**P0-a (rejection + guards):**

| File | Change |
|---|---|
| `src/semantic/mod.rs` | Assignment-target shape check in `analyze_infix_expression` (`5988+`), before RHS/LHS reads; emit fatal diagnostic with the infix span. |
| `src/diagnostic.rs` | New diagnostic code for the rejected assignment target; fatal severity/marker. |
| `src/diagnostic_collector.rs` | `has_fatal()` (pattern of `has_errors()`, `89–93`). |
| `src/main.rs` | Exit unconditionally on fatal, at the semantic gate (`1120`) and the MIR gate (`1929`). |
| `src/mir_to_ir.rs` | `generate_assign_ir` (`4422`): hard `backend_error` instead of `place_to_string` fallback (`4509`) for unsupported projections. |
| `src/ast_to_mir.rs` | Residual guard before the generic fall-through (`6861`) so an unsupported target cannot become a dead-temp store. |
| tests/fixtures | New negative fixtures for rows 6–14, 24; positive fixtures for rows 1–5; a unit test constructing an `Index` place and asserting the backend hard error. **No golden regeneration without owner review.** |

**P0-b (completion, not authorized):**

| File | Change |
|---|---|
| `src/qamar/runtime.c` | Non-cloning element/box accessors; defined bounds failure. |
| `src/ast_to_mir.rs` | Borrow-based base evaluation; nested non-cloning access; pointer-mediated store emission. |
| `src/mir_to_ir.rs` | Store-through-pointer ownership rules for element fields (dup string / box aggregate / clone array; release old value). |
| `src/drop_elaboration.rs` | Container-owned element invariant; init-state documentation/tests. |
| `src/semantic_arena.rs` | Only if the Arena path later gains indexing; otherwise unchanged. |
| tests/fixtures | Full matrix, optimizer on/off, heap-integrity evidence. |

**Explicitly out of scope for both:** ownership gate verdict semantics, Arena behavior, Rust reference tree,
goldens without owner review, Git operations, cleanup/deletions.

---

## 9. Risks

1. **Misleading diagnostic preemption.** The parameter case already fails at semantic analysis with `E30003`
   (`p_param`). The new check must run first and suppress/avoid the spurious moved-value error for rejected
   shapes; otherwise users see a wrong reason.
2. **Cross-function ownership collision.** `var_local_ids` is name-keyed (`semantic/mod.rs:2596–2610`), so
   caller and callee share move state. This is a pre-existing defect that P0-a must not depend on; the check
   must be purely syntactic/type-based.
3. **Compatibility regression for R0.** Rejecting all indexed assignment breaks currently working programs;
   keeping R0 keeps an unaudited contract. Either way, corpus and golden impact must be triaged before closure.
4. **Fatal channel design.** Adding a new severity/flag touches shared diagnostic plumbing; a mistake could
   make unrelated errors non-overridable or make fatal errors overridable. Requires focused tests.
5. **Backend guard fallout.** Any existing producer of a non-Field/Deref place (even a dead one) would begin
   failing hard. The guard must be validated against the full test suite.
6. **Completion ABI risk.** Non-cloning accessors change ownership assumptions; incorrect release logic in
   the new store path can introduce double frees or leaks. Require runtime heap-integrity evidence, not build
   success.
7. **OOB fail-open remains.** P0-a does not fix out-of-bounds element stores for R0; P0-b must define a
   failure policy. Until then the risk is documented, not closed.
8. **Optimizer assumptions.** No optimizer pass handles `Index` places. The defense-in-depth guard prevents
   invalid IR, but the completion must not activate `Projection::Index` silently.

---

## 10. Acceptance criteria

P0-a is acceptable only when all of the following are demonstrated:

1. Every row 6–14 and 24 in section 7 exits `1` with a source-located diagnostic naming the unsupported
   assignment target; no executable is produced; `--force` does not change the outcome.
2. No accepted assignment shape produces a dead-temp store: the generic fall-through cannot be reached with a
   non-place target (source review + test).
3. The backend hard error is proven by a unit test that constructs a place with a non-Field/non-Deref
   projection.
4. R0 (if kept) is covered by positive tests for string/number/struct, read-after-write, overwrite release,
   and drop; its copy-store contract is documented.
5. Diagnostics are optimizer-independent (same with `SHAHIN_NO_MIR_OPT=1`).
6. The existing test suite result is baseline-consistent; any golden change is explicitly reviewed by the
   owner, never auto-regenerated.
7. No Arena behavior change; no ownership-gate verdict change; no Git mutation; no cleanup/deletion.

P0-b has its own acceptance criteria (runtime outputs, borrow conflicts, init/Drop, heap integrity,
optimizer on/off), to be stated in a separate directive.

---

## 11. Readiness for approval

**Design review: COMPLETE.** Root cause, exact locations, execution trace, Q1–Q7 answers, alternative
analysis, recommended architecture, ownership/Drop implications, test matrix, file scope, risks and
acceptance criteria are delivered. Evidence is reproducible from `.temp/p01/`.

**Implementation: NOT STARTED and NOT AUTHORIZED.** No source, test, golden, contract, Arena, or runtime file
was modified. The next step requires an explicit owner decision on:

1. the P0-a rejection boundary (uniform rejection vs the R0 carve-out in 6.1);
2. the fatal-diagnostic channel design (new severity vs dedicated flag);
3. whether to authorize P0-b immediately or keep it as a separate package.

Until that approval, this package stops here, as directed.

*(Section 11 records the state at delivery of the review. The three open decisions were subsequently made
under the leadership charter and P0-a was implemented; see section 12.)*

---

## 12. Leadership decision and implementation record (P0-a)

**Authority.** The project owner issued the *Full Autonomous Project Leadership Charter* after this review
was delivered. It grants full technical/architectural/executive leadership, explicitly lists
"معالجة مشكلة الإسناد بالفهرسة والتمييز بين Place وValue" and "إصلاح حدود القبول الصامت" as priorities, and
requires the invariant *no silent fallback / no silent data loss*. Owner-approval-only operations (destructive
Git, public release, asset/secret transfers, wide deletions) were not touched.

### 12.1 Decisions on the three open questions

1. **Boundary: keep the R0 carve-out.** `local[i] = v` with `local` bound to an `Array` remains accepted.
   Runtime evidence (`p_direct_str`, `p_direct_num`, `p_whole_elem`) shows a coherent copy-store with slot
   release, and rejecting it would break working programs. Every shape in R1–R5 is rejected. The R0
   out-of-bounds fail-open (`p_oob`) is explicitly *not* closed by P0-a; it is P0-b scope.
2. **Channel: existing unconditional gates plus one fatal marker.** The rejection is a semantic-phase
   ownership error (`E30012`) that reaches `main.rs:1820`, which already exits unconditionally (not
   `--force`-overridable). In addition, `DiagnosticCollector` gained a `fatal` marker (`emit_fatal`,
   `mark_fatal`, `has_fatal`, propagated by `extend`, reset by `clear`) and `main.rs` exits on it before the
   `!use_force` MIR gate. This closes the residual lowering guard against `--force`.
3. **P0-b stays a separate package.** No runtime, ownership-gate verdict, Arena, Drop scheduler, optimizer,
   or contract file was changed.

### 12.2 Implemented surface

| File | Change |
|---|---|
| `src/semantic/mod.rs` | `unsupported_assignment_target` / `non_index_place_issue` / `indexed_assignment_target_issue`; check inserted in `analyze_infix_expression` after the void-RHS check and before the left side is analyzed as a read; returns `Unknown` after emitting `E30012`. Undeclared bases deliberately fall through so name resolution reports `E20001` instead of a shape error. `local[i]` is accepted only when `local` resolves to `ShahinType::Array`; `TypeVar`/`Unknown` are rejected (fail closed). |
| `src/diagnostic.rs` | `OWN_UNSUPPORTED_ASSIGNMENT_TARGET = ownership(12)` → `E30012`; `MIR_UNSUPPORTED_ASSIGNMENT_TARGET = mir(5)` → `E40005`. |
| `src/diagnostic_collector.rs` | Fatal marker: `fatal` field, `emit_fatal`, `mark_fatal`, `has_fatal`, merge in `extend`, reset in `clear`. |
| `src/main.rs` | Unconditional exit when `has_fatal()` before the MIR `has_errors()` gate, so `--force` cannot override a compiler-invariant violation. |
| `src/ast_to_mir.rs` | `is_direct_store_target` + `emit_fatal_diagnostic`; guard before the generic fall-through in `lower_infix_expression`, so an unsupported target cannot become a dead-temp store even if the semantic gate were bypassed. |
| `src/mir_to_ir.rs` | `generate_assign_ir`: any projection remaining after the all-Field and Deref handlers is a hard `backend_error` instead of the `place_to_string` fallback (which would emit an invalid operand). |
| `tests/p0a_assignment_target_gate.rs` | 14 tests: rejected R1–R5 shapes, no-`E30003` masking, accepted R0 string/number/struct, whole-local, nested field path, pointer deref, R0→`shahin_array_set` lowering, backend `Index`-projection hard error, fatal-channel merge/clear. |

No golden file was regenerated. No test, contract, docs, runtime, or Arena file was modified.

### 12.3 Evidence collected after implementation

- `p_core` (two R1 sites) → exit `1`, two `E30012`, no `E30003`; same with `--force`.
- `p_self_field`, `p_nested_struct`, `p_binding_rhs`, `p_silent_move_loss`, `p_annotated` → exit `1` with
  `E30012` on the index-crossing line. These fixtures are *mixed*: their R0 line remains accepted, but the
  file fails because it also contains an R1 line. `p_nested_struct`/`p_three_level` are rows 8/10 and were
  expected to be rejected.
- `p_field_array` (R3), `p_call_base` (R3), `p_nested_index` (R2), `p_string_index_write` (R4),
  `p_nonplace` (R5) → exit `1` with the shape-specific `E30012`.
- `p_direct_str` / `p_direct_num` / `p_whole_elem` → exit `0` with correct output (`ب`, `9`, `ب`/`ج`).
- `p_field_chain_ok` (nested field path, single field, whole-local) → exit `0`, output `ب`, `2`, `2`.
- `p_string_index_read` (a read, not a store) → unchanged, exit `0`.

### 12.4 Known residuals after P0-a

1. **R0 out-of-bounds** was still silently ignored (`p_oob`) right after P0-a; **closed by P0-b** (section
   13): the runtime now aborts with `array index out of bounds` and exit code 3.
2. **`p_param` still reports `E30003`** for the R0 parameter body and for a consumed array argument. That is
   the name-keyed, cross-function ownership-state defect (Q5, task #28), not a masking of `E30012`; the R1
   site itself now reports only `E30012`.
3. **`--force` bypasses ordinary semantic/lowering diagnostics only.** `E30012` and `E40005` are outside that
   escape hatch by design.
4. **Compatibility change (superseded by P0-b).** Programs that compiled while silently losing indexed field
   stores now fail to compile under P0-a alone. P0-b restores those shapes with a correct lowering, so this
   migration cost is removed for R1–R3; only genuinely unaddressable bases (call results, non-arrays) remain
   rejected.
5. **CI baseline is not fully green for unrelated reasons**: `tests/e10_collection_contracts.rs` did not
   compile (`ArenaTypeKind::List`/`Map`) — **repaired, see section 14** — and
   `tests/architecture/inv_static_common.rs` reports pre-existing INV-08/INV-14 violations in
   `ownership_gate.rs` and `type_inference/*`. Neither is caused by P0-a. The `shahin` library unit suite is
   green (1942 passed).

---

## 13. P0-b implementation record (runtime element lvalue)

### 13.1 Decision: address the slot, never a read copy

Three families were on the table:

- **Reject only (P0-a).** Fail-closed but leaves an entire language shape unusable; shipped as the interim.
- **Read–modify–write-back.** Materialize the element, mutate the temporary, copy it back. The copy-back must
  run after every statement, and an early exit or an alias silently loses the store. Rejected: it recreates
  the original defect in a different place.
- **Runtime element handles (shipped).** `shahin_array_element_handle(array, index)` returns the address of
  the slot word; `shahin_array_element_box(array, index, box_size)` boxes the slot's aggregate on first
  touch (and returns the existing box afterwards). Both validate the descriptor and the bounds and abort on
  violation. The returned pointer is a *borrowed view*: the container owns the slot, so the temporary is
  exempt from drop scheduling.

### 13.2 Implemented surface

| File | Change |
|---|---|
| `src/qamar/runtime.c` | `shahin_array_index_is_valid` aborts (after `fflush`) on an invalid descriptor or an out-of-bounds index instead of returning silently. New `shahin_array_element_handle` and `shahin_array_element_box`; both abort on null/invalid/OOB, and `element_handle` additionally rejects non-pointer-sized slots. `shahin_array2d_get/set` abort on null/OOB. |
| `src/mir_to_ir.rs` | Declares both runtime helpers. In the `Terminator::Call` path, `shahin_array_element_box` gets its element size appended from the *static* element type of the array operand; a non-boxed or non-deep-cloneable element is a hard `backend_error`, never a guessed size. |
| `src/ast_to_mir.rs` | New module-scope `StoreTarget` (`Place` = addressable frame slot, `Element` = runtime container slot) and recursive `resolve_store_target`; `*` / `DereferenceExpression` push `Projection::Deref`; an index rooted at another element routes through `shahin_array_element_handle`. The indexed block now runs at the *start* of `lower_infix_expression`, before the generic field/deref paths that would store through an uninitialised handle. `needs_drop`/`local_is_borrowed_element_handle` keep borrowed handles out of the scope sweep. |
| `src/nll.rs` | Drop scheduling skips the destination of `shahin_array_element_handle` / `..._box`. |
| `src/ownership_gate.rs` | `is_array_element_lvalue_view` exempts the same destinations from `OGA-DROP-MISSING-DROP`: the container's own drop releases the slot, so the view owes no destruction. |
| `src/semantic/mod.rs` | `indexed_store_target_issue` now *accepts* field-through-index, nested index, and field-of-indexed-container targets whose base is a stable place; unstable bases (call results) and non-array bases keep `E30012`. `E30003` is not emitted for the accepted shapes. |
| `tests/p0a_assignment_target_gate.rs` | Four former rejection cases flipped to acceptance; `accepted_index_store_reports_no_moved_value_error`; new lowering contracts: exactly one `element_box` destination + one `Field`-projected assign for `م[0].اسم`, exactly one `element_handle` destination + `shahin_array_set` for `م[0][0]`, and zero `Index`-projected assign destinations in both. 16 tests total. |
| `tests/p0b_index_lvalue.rs` | 8 runtime cells against the real binary: field-through-element (string + numeric field), nested element, overwrite from place then literal, array field inside an element, two-level field path, a whole aggregate stored into an element field, out-of-bounds abort, and the use-after-move rejection for a consumed binding. |

### 13.3 Semantics locked by evidence

- `م[i] = v` is unchanged (R0): a container copy-store lowered to `shahin_array_set`; the backend duplicates
  a `نص` read from a place and deep-clones an array copy, and the owning setter releases the replaced slot.
- `م[i].حقل = v` lowers to `element_box` + a field store through the box handle.
- `م[i][j] = v` lowers to `element_handle` for the outer element, then `shahin_array_set` on the inner array.
- `م[i].حقل[j] = v` lowers to `element_handle`, a pointer-typed field load, then a set on the nested array.
- Storing a string binding into an element field **consumes** the binding; a later read is rejected with
  `OGA-UAM-USE` (use-after-move). This matches a field store on a local struct.
- Out of bounds is a defined abort (`Error: array index out of bounds: N (length: M)`, process exit 3); no
  statement after the refused store runs, and no `0xc0000005`/`0xc0000374` is reachable.
- Call-result bases, indexing a non-array, and a field on a call result stay rejected (`E30012`): P0-a's
  fail-closed surface is preserved.

### 13.4 Evidence

- `cargo test --test p0a_assignment_target_gate` → **16 passed**.
- `cargo test --test p0b_index_lvalue` → **8 passed** (all cells compile *and* run).
- `cargo test --lib` → **1942 passed**, 0 failed, 7 ignored.
- Full regression, all **181 other targets** (the whole `--tests` set except the non-compiling `e10_collection_contracts`,
  task #34) run with `--no-fail-fast`: **1676 passed, 128 failed, 14 ignored; 35 targets carry failures**. Every
  failure sits in the pre-existing families recorded by the audit — type system/generics (`e3_*`, `e15`–`e18`,
  `mfc_*`, `e1_*`), pattern/iflet gates (`g6`–`g8`), ownership-gate strictness (`ownership_gate_e2e_halt`, the
  `ownership_gate_identity_*` cells, `ownership_r4_gates`, `ownership_edge_cases`), and the c2 witness
  (task #35). No failure names an indexed store, an element handle, or either P0 target. The directly adjacent
  targets are green: `ownership_indexed_read_copy` 3/3, `ownership_field_store` 11/11,
  `ownership_array_literal_transfer` 2/2, `codegen_field_string_owner` 4/4.
- Superseded by the single-command run in section 14.3 (after the e10 gate was repaired): **189 targets,
  3671 passed, 132 failed, 21 ignored**. The extra four failures are exactly the known
  `tests/architecture/main.rs` INV-08/INV-14 cells; no target regressed.

### 13.5 Residuals after P0-b

1. **`مصفوفة_جديدة(N)` infers `مصفوفة<عدد>`** even when annotated `مصفوفة<شخصيه>`. Pre-existing generic
   inference limitation, not caused by P0-b; the probe `p_elem_field_fresh` is set aside until it is fixed.
2. **The handle is an untracked raw pointer.** It is compiler-internal and confined to one store expression;
   the borrow checker has no relation between the handle and its container. The lowering must stay
   statement-local for this to remain sound.
3. **`--arena` pipeline unchanged.** P0-b lives in the shipping legacy pipeline; the experimental arena
   pipeline has no indexed-lvalue support yet.
4. **CI baseline still has one unrelated red family.** The e10 compile gate is repaired (section 14); the
   INV-08/INV-14 architecture cells (section 12.4 item 5) still fail for pre-existing reasons.

---

## 14. CI compile gate repair (task #34)

The `e10_collection_contracts` target failed to compile, so `cargo test --tests` aborted before running
anything. Repairing it exposed two genuine arena gaps, which are fixed here rather than papered over in the
test.

### 14.1 Causes

1. **Test asserted a representation that does not exist.** The test expected `ArenaTypeKind::List` /
   `::Map`. The arena has no such variants: builtin generic collections are `Generic(SymbolId, Vec<TypeId>)`,
   and the shipping `ShahinType` mirrors that as `Generic(name, args)` with
   `ShahinType::is_builtin_collection_type(name, arity)` as the one classifier.
2. **Arena annotation resolution had no collection path.** `resolve_annotation_kind` handled
   `مصفوفة`/`خيار`/`نتيجة` and fell through to `resolve_named_type` for `قائمة<..>`/`خريطة<..>`, which
   produced `Unknown`. A collection annotation therefore carried no identity at all — the e10 "three distinct
   types" contract could not hold in the arena.
3. **An uninitialized annotated declaration was lowered as an expression.** `convert.rs` stores a synthesized
   `Node::TypeAnnotation` in the `value` slot of a declaration with no initializer. `arena_to_mir`'s
   `LetStatement` arm fed that node to `lower_expression`, which rejected it as
   `AO-ARENA-UNSUPPORTED-EXPR (Discriminant(60))`.

### 14.2 Implemented surface

| File | Change |
|---|---|
| `src/semantic_arena.rs` | `collection_arity` (نوع 1 for `قائمة`/`list`, 2 for `خريطة`/`map`) and `resolve_collection_annotation` (argv through `resolve_element_kind`, interned as `Generic`; wrong arity fails closed to `Unknown`). Wired into both `resolve_annotation_kind` and `resolve_element_kind`, so nested shapes such as `قائمة<خريطة<نص، عدد>>` resolve structurally. The interned name is canonicalized through `normalize_arabic_name`. |
| `src/arena_to_mir.rs` | The `LetStatement` arm returns after `StorageLive` when the value node is a `TypeAnnotation`: there is no RHS, and the slot stays uninitialized — no default-value-as-init, no fabricated expression. |
| `tests/e10_collection_contracts.rs` | Assertions rewritten to the real representation: `ShahinType::Array(..)` for `مصفوفه`, `Generic(قائمة, [نص])`, `Generic(خريطة, [نص, عدد])`, distinctness across all three, plus the existing `is_builtin_collection_type` arity checks. |

No production semantics changed: collections already had this representation in the shipping pipeline; the
arena resolver now agrees with it.

### 14.3 Evidence

- `cargo test --test e10_collection_contracts` → **9 passed**, 0 failed.
- Single-command full run, `cargo test --tests --no-fail-fast` → **189 targets, 3671 passed, 132 failed,
  21 ignored**. This is the first run the command has been able to start since the e10 breakage.
- The 36 failing targets are exactly the previously recorded families plus `tests/architecture/main.rs`
  (INV-08/INV-14). A set diff against the section 13.4 run shows **no target newly failing**; the four extra
  failing tests are those architecture cells.
- The 10M-program fuzz target (`quality_million_fuzz`) passed in 819 s.

### 14.4 Residual

The arena pipeline still has no indexed-lvalue support (section 13.5 item 3). The c2 witness is green after the
U3 adjudication in the ownership plan, continuation 38: U3 is a by-value-parameter borrow, not a
use-after-move, and is now an Accept witness.


