# AO-CORPUS-TRIAGE-01 — Why 261 of 648 corpus files never reach the gate

*Package:* `AO-CORPUS-TRIAGE-01` (read-only triage + one verified defect).
*Status:* **classification complete**; **F1 verified as a real front-end defect**.
*Prepared:* 2026-10-17.
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · HEAD `df1efa2`.
*Tooling:* `target/d1-evidence/classify.ps1`, `messages.ps1` (per-file, 25 s timeout).

---

## 1. Method

The ownership work measured the whole corpus: **648** `.sha`/`.wtd` sources →
**362 Accept / 25 Reject / 261 never reach the ownership gate**. This triage
classifies the 261 by *reason*, from the compiler's own output, then reduces the
dominant reasons to minimal reproductions.

Raw artefacts: `nogate_files.txt` (the 261), `nogate_classes.txt`
(`name|category`), `sem_sample.txt` + `sem_messages.txt` (3 046 messages from a
60-file sample).

## 2. Classification of the 261

| category | files | note |
|---|---|---|
| `semantic` (تحليل دلالي) | **250** | the semantic analyzer rejected the program |
| `other` | 5 | probe fragments (no entry point / empty) |
| `source-not-found` | 2 | the corpus list references files that no longer exist |
| `ICE` (panic) | **0** | — |
| `timeout` | **0** | — |
| `parse` (نحوي) | **0** | — |

**Reading:** the front end is not crashing and not failing to parse; it is
*rejecting*. The wall is the semantic analyzer (`semantic_arena`), not the parser
and not the ownership gate.

## 3. What the semantic failures actually say

Message shapes over the 60-file sample (3 046 messages):

| count | message shape | code |
|---|---|---|
| 1 565 | `المتغير 'X' غير معرّف` | E20001 |
| 499 | `خطأ داخلي في الملكية: توقيع الملكية مفقود للدالة 'X'` | E30003 |
| 260 | `لا يمكن الوصول لحقل 'X' على النوع غير معروف` | E20004 |
| 181 | `تضارب في الأنواع: عدد لا يتطابق مع منطقي` | E20003 |
| 83 | `شرط يجب أن يكون من نوع منطقي، وليس من نوع 'X'` | E20003 |
| 60 | `النوع 'X' غير معرّف كهيكل` | E20001 |
| 55 | `لا يمكن إنشاء استعارة من تعبير مجهول النوع` | — |
| 55 | `خطأ ملكية: استخدام متغير منقول (Moved Value) 'X'` | E30001 |
| 42 / 34 | `تضارب في الأنواع: عدد لا يتطابق مع &منطقي` / `… مع نص` | E20003 |

Most affected files are the **self-hosting sources**:
`محلل_نحوي.sha` (385), `محلل_مفردات.sha` (339), `فاحص_أنواع.sha` (290),
`مولّد_شفرة.sha` (121), `lexer.sha` (85), `comprehensive_test.sha` (62).

## 4. Root causes, and what is verified

### F1 — condition typing is **inconsistent** (verified defect)

| program | result |
|---|---|
| `اذا (1) { اطبع(1) }` | **rejected** — `[errorE20003] تضارب في الأنواع: عدد لا يتطابق مع منطقي`, `شرط يجب أن يكون من نوع منطقي، وليس من نوع 'عدد'` |
| `متغير ع = 3; طالما (ع) { ع = ع - 1 }` | **accepted** (exit 0) |
| `متغير ع = 3; طالما (ع > 0) { … }` | **accepted** |

A numeric **literal** condition is rejected while a numeric **variable** condition
is accepted: the checker applies the "condition must be `منطقي`" rule on one path
and not the other. Whichever policy is intended (strict booleans, or C-style
truthiness), the two paths must agree — today a program's validity depends on
whether the operand is a literal.

This shape (`E20003` type-conflict + "condition must be boolean") accounts for the
largest *non-cascade* block: 181 + 83 + 42 + 34 ≈ **340 messages** in the sample.

### F6 — array INDEXING generates invalid LLVM IR (verified, **blocks executables**)

```shahin
دالة الرئيسيه() {
    متغير م = [1, 2, 3]
    اطبع(م[0])
}
```

```
❌ خطأ في التجميع: LL IR compilation failed: llc.exe: error: output.exe.ll:87:27:
   error: invalid getelementptr indices
     %5 = getelementptr i8*, i8** %1, i32 0, i32 0
```

The array value is a bare `i8*`, so a two-index `getelementptr` on an `i8**` slot is
invalid IR. **Any program that indexes an array therefore cannot produce an
executable**, which is a hard blocker for the language's own `مصفوفة` library — and
it is invisible in MIR-level audits (the MIR is well-formed; the *codegen* is not).
This was found while verifying F2 and is the highest-value item in this document.

**Status: fails closed (shipped).** Two representations of "array" exist and do not
compose: the stdlib's opaque runtime handle (`i8*`, built by `مصفوفة_جديدة` /
`مصفوفة_عين`) and the literal's inferred aggregate type. Every attempt to bridge them
was measured:

| attempt | result |
|---|---|
| per-element field stores (original) | **invalid IR** — `getelementptr i8*, i8** %slot, i32 0, i32 <i>` on a scalar pointee; no executable |
| `shahin_array_new` + `shahin_array_set` runtime calls | IR valid, executable produced, **correct value printed** — but the binding and the literal name two different TypeIds for one array, so the value gets **two destruction sites** → `STATUS_HEAP_CORRUPTION (0xc0000374)` on exit, and the gate **accepted** it (`[GATE-REPORT] verdict=Accept`, two `GATE-REC-DROP` rows for the same array type) |
| same, with the literal built into the binding's own slot (shape-based compatibility) | still two locals — the binding's inferred type and the literal's interned type remain distinct |

So the literal now reports, before any code generation:

```
[errorE40001] المصفوفات الحرفية `[..]` غير مدعومة بعد؛ استخدم `مصفوفة_جديدة(n)` ثم
              `مصفوفة_عين(م, i, قيمة)` (extern من المكتبة القياسية)
```

pinned by `tests/cli_ownership_loop_cells::d4_array_literal_fails_closed_with_an_actionable_message`
(replacing the cell that used to assert `Accept`; flipping that cell back is the exit
criterion). Two follow-ups are now precisely scoped:

* **F6-a — unify the array type identity.** One TypeId per array type across
  inference and interning, so a literal and its binding agree; then the runtime idiom
  can build in place and the double destruction disappears.
* **F6-b — extern stdlib calls are not mapped to runtime names.** The documented
  idiom `مصفوفة_جديدة / مصفوفة_عين / مصفوفة_احصل` emits
  `call void @w_x645x635x641x648x641x647_x639x64ax646(...)` — a *mangled user name* —
  instead of `shahin_array_new/set/get`, so `llc` fails with `use of undefined value`.
  The runtime names exist (`get_c_runtime_name` maps `مصفوفة_جديدة`) but the extern
  declaration path bypasses the map.
* **F6-c — element ABI.** `call void @shahin_array_set(i8* %arr, i64 0, i64 1)` passes
  an unboxed `i64` where the runtime declares `i8*`; numeric arrays "work" only
  because the runtime stores and returns the same bits.

### F2 — `لكل x في y` (collection iteration) is not implemented (verified; diagnostic shipped)

```
[errorE20001] المتغير 'في' غير معرّف
[errorE20001] المتغير 'عنصر' غير معرّف
[errorE30003] … توقيع الملكية مفقود للدالة 'م {  }'
```

`في` is lexed as an **identifier**, so the loop head is parsed as an expression and
everything downstream cascades. `spec/02_syntax.md` already documents this form as
an unsupported draft, but the compiler gives no diagnostic saying so — it emits
confusing cascades instead.

Scope measured: **2 of 648 files** use `لكل … في …`. It is a *feature gap*, not the
dominant cause — an important correction to the first hypothesis.

**Shipped in this pass:** the parser recognises the form, reports it **once** with
the supported alternative, and recovers by consuming the head and the body so the
rest of the file still parses:

```
[PARSE] 3 syntax diagnostic(s) (parsing continued in recovery mode):
  - صيغة التكرار على مجموعة `لكل عنصر في <مجموعة>` غير مدعومة بعد؛
    استخدم `لكل عنصر من 0 إلى <الطول>` مع الفهرسة
```

Two further parser diagnostics follow from the recovery path (they are honest parse
messages, not the old semantic cascade). Root cause of the *cascade* itself: the
driver **discarded `parser.errors()`** (`drop(p)` before anything read them), so
the parser's own message never reached the user and only the downstream semantic
noise was visible. The driver now prints them as `[PARSE]` warnings (capped at 20) —
recovery continues, so no program that compiled before changed behaviour
(`cargo test --lib`: 1775 passed / 28 failed, diff 0).

### F3 — missing ownership signatures for builtins (499 messages)

`توقيع الملكية مفقود للدالة 'ASCII'` and `… 'مصفوفه_جديد'` are **builtin/stdlib**
functions, so the ownership signature registry has no entry for them and every call
site is rejected with an `E30003` "internal ownership error". (The same message can
also be produced for garbage names such as `'م {  }'` when the construct is
mis-parsed — see F2.)

### F4 — field access on an unknown type (260 messages)

`لا يمكن الوصول لحقل 'X' على النوع غير معروف` — the expression's type is `Unknown`
before field resolution, i.e. type inference gives up on the receiver.

### F5 — real move diagnostics, with poor spans (55 + 10 messages)

`استخدام متغير منقول` / `E30001` are genuine ownership diagnostics, but the message
names the local by **id** (`'18'`) and reports a degenerate span (`21:1-21:1`).
Diagnostics-quality issue, not a semantics issue.

## 5. Recommendation (dependency-ordered)

0. **F6 — array indexing → invalid IR.** Blocks *any* executable that indexes an
   array; must be fixed before feature work on arrays or on the stdlib `مصفوفة`.
1. **F1 — one policy for conditions.** Cheap, and it unblocks a whole class. Decide
   "strict `منطقي`" *or* "C-style truthiness", then apply it on **both** the literal
   and non-literal paths. (The corpus leans towards truthiness: it was written that
   way.)
2. **F3 — ownership signatures for builtins.** Register the stdlib/builtin surface
   (or exempt it explicitly) so `E30003` stops firing on legal calls. This is
   ownership-adjacent and small.
3. **F2 — `لكل x في y`.** Either implement it (high user value: iterating arrays
   without indices) or reject it with a clear "unsupported form, use `لكل i من … إلى …`"
   diagnostic. Doing *both* (diagnostic now, feature later) is cheapest.
4. **F4 — inference for receivers.** Investigate why the receiver types as `Unknown`.
5. **F5 — diagnostics quality.** Real variable names and real spans.

## 6. Caveats (not established here)

* Whether the four self-hosting sources are written against a *different* dialect of
  the language was **not** determined; they dominate the failure counts, so their
  status should be decided explicitly (fix the compiler or re-target the sources).
* The 25 gate `Reject`s were **not** re-triaged in this pass (they are a separate
  population: they parse and analyse, and fail an ownership obligation).
* Nothing here changes compiler behaviour: this document is read-only evidence plus
  one verified defect report (F1).
---

## 7. Update — F6-b FIXED (and F3 re-characterised)

*Appended after the triage above; supersedes the `F6-b` bullet in section 4.*

### 7.1 F6-b — the two runtime-name tables were unified

Two tables mapped Arabic builtin names to C-runtime symbols:

* `lower_function` (used when a function is **defined**) — carried the array, dict and
  time entry points;
* `get_c_runtime_name` (used when a function is **called**) — a sanitised-key table
  that never carried the array names.

They drifted, so `مصفوفة_عين(م, 0, 7)` emitted
`call void @w_x645x635x641x648x641x647_x639x64ax646(...)` — a mangled **user** name —
and `llc` failed with `use of undefined value`. There is now a single
`builtin_runtime_name` consulted by **both** paths, normalising Arabic orthography
(the lexer folds `ة` → `ه`; the table is canonical).

**Verified end-to-end** — the documented idiom, which had never worked:

```shahin
دالة الرئيسيه() {
    متغير م = مصفوفة_جديده(3)
    مصفوفة_عين(م, 0, 7)
    اطبع(مصفوفة_احصل(م, 0))
}
```

→ compiles, links, runs, prints `7`, **exit 0**. (Before: `use of undefined value`,
no executable.)

Regression: `cargo test --lib` = **1775 passed / 28 failed / 7 ignored**, the 28
failing names byte-identical to the baseline; all 12 ownership cells pass.

### 7.2 F3 — it is a NAME-KEY mismatch, in three classes

Measured again after F6-b (60 `E30003` occurrences on `comprehensive_test.sha` alone),
the failures are **key mismatches between registration and lookup**, not missing
builtins:

| class | example | cause |
|---|---|---|
| orthography | registered `مصفوفة_…`, called `مصفوفه_…` | the lexer folds `ة` → `ه` in identifiers; registry keys are canonical |
| suffix variant | registered `مصفوفة_جديدة`, called `مصفوفه_جديد` | two spellings of one entry point circulate in the corpus |
| embedded space | `دالة قانون_ ASCII(ح: عدد)` defined, called as `ASCII` | the source name contains a space, so definition and call resolve to different keys |

`get_c_runtime_name` now normalises orthography (7.1); the **ownership signature
registry does not yet**, and it has no story for the other two classes. The fix is one
shared key normaliser applied on **both** sides of the registry, plus a decision about
spaces inside identifiers.

### 7.3 Still open in this cluster

* **F6-a** — one TypeId per array type across inference and interning, so an array
  literal can be built in place and carry a single destruction site. Until then
  `[1, 2, 3]` keeps failing closed with the actionable message (section 4, F6).
* **F6-c** — array element ABI: `i64` is passed where the runtime declares `i8*`.
* **F1** — condition typing policy (needs an owner decision).
* **F4** — field access on `Unknown` (260 messages).
* **F5** — diagnostics quality (`'18'` instead of a name, degenerate spans).
---

## 8. Update — F6-a attempted, root cause advanced, literal still fails closed

*Appended after section 7.*

### 8.1 FIXED: array-literal type inference

`infer_type_from_expression` had **no `ArrayLiteral` arm** and fell through to the
final `number_type()` fallback. So `متغير م = [1, 2, 3]` declared `م` as a **Number**
while `lower_array_literal` interned `Array(Number, None)` — two identities for one
value. The arm is now present (array of the first element's type), which is a plain
correctness fix independent of the literal's fate.

### 8.2 Measured: the literal still creates two owners

| attempt | measured result |
|---|---|
| literal lowered with runtime calls (`shahin_array_new` + `shahin_array_set`) | IR valid, exe produced, **correct value printed**, but `STATUS_HEAP_CORRUPTION` (0xc0000374) at teardown |
| bind into the caller's place, gated on an array **type lookup** | rejected — the lookup does not see the array, so a second local is created anyway |
| bind into the caller's place **unconditionally** | still **two** drop records (`GATE-REC-DROP` local 1 *and* local 0), corruption persists |
| ownership hand-over at the binding site (`moved_locals` for an anonymous drop-needing temporary) | did not match the operand shape — still two owners |

Root cause of the failure to bind in place: the literal is lowered through the
**generic expression path** (`lower_consuming_expression`), not through the
`lower_variable` arm that offers its target place, so the target never reaches
`lower_array_literal`. Fixing it means routing array literals through the binding in
the expression dispatch — a structural change, not a local patch. The hand-over
attempt was **reverted**: it changed ownership behaviour without fixing anything, and
an unverified change in a destruction path is exactly what this codebase must not
carry.

### 8.3 State (deliberate)

* The **documented runtime idiom works**: `مصفوفة_جديده(3)` + `مصفوفة_عين` +
  `مصفوفة_احصل` → prints `7`, exit 0 (section 7.1).
* The **literal fails closed** with `errorE40001` and the actionable message; the
  pinned cell `d4_array_literal_fails_closed_with_an_actionable_message` asserts
  exactly that, and flipping it to `Accept` remains the exit criterion.
* The gate **accepted** the double-free program (`verdict=Accept`, two drop records
  for one handle). That is an ownership-gate blind spot worth its own package: the
  DBLFREE obligation did not see two destruction sites for the same alias because the
  drop records belong to two *different* locals.

Baseline after the revert: `cargo test --lib` = **1775 passed / 28 failed / 7
ignored**, 28 names diff = 0; the 12 ownership cells pass.
---

## 9. Correction — the gate blind spot is a GATE/SCHEDULE inconsistency, not "DBLFREE misses aliases"

Section 8.3 said the gate "accepted a double free". Measured precisely, the picture
is narrower and more useful:

* **Assignment moves.** `متغير ن = م` (both arrays) is lowered as a **Move**, and the
  later use of `م` is rejected (`خطأ ملكية: استخدام متغير منقول (Moved Value) 'م'`,
  exit 1). The language is sound here, and the gate enforces it.
* **The double free is the literal's temporary.** For `متغير م = [1, 2, 3]` the
  literal result lives in an anonymous temporary and the binding emits
  `Assign(م, Copy(temp))`. Two things then disagree:
  * the gate's owner model **exempts** the temporary (`evaluate_drop`'s
    `aliased_into_destroyed` rule: the whole value lives on in a destroyed owner), so
    no `OGA-DROP-MISSING-DROP` is raised; but
  * the **schedule** still emits a `Drop` for the temporary, so codegen frees the
    handle once for the temporary and once for `م`.

  Both `GATE-REC-DROP` rows are real drops; they belong to different locals, so the
  exactly-once obligation is satisfied *per local* and `OGA-DBLFREE` (R1/R3) has
  nothing to report. The defect is therefore **inconsistency between the gate's owner
  model and the emitted schedule**, not a missing alias analysis.

Consequence for the next package: either the schedule stops emitting the temporary's
`Drop` (making it agree with the gate's exemption, and in general preventing this
class of double free), or the gate starts reporting the mismatch. The first is the
sounder fix; the second is the safety net. Until then the literal keeps failing
closed, which is why this is documented rather than shipped.
---

## 10. Attempted the schedule-side fix — measured, reverted

Section 9 concluded that the schedule must stop destroying the aliased temporary. The
mechanism was then located exactly:

```rust
// src/nll.rs — insert_automatic_drops
for (local_id, local_decl) in mir.locals.iter().enumerate() {
    if !needs_drop(&local_decl.ty, semantic) { continue; }
    if let Some(last_use) = analyzer.last_use.get(&local_id) { /* insert Drop */ }
}
```

It visits **every** drop-owning local and inserts one destructor per local, so a
temporary and its binding each get one — which is precisely the two-owner situation.

The rule implemented was: a local whose value is copied into another drop-owning local
(`Assign(dest, Use(_, Copy(_, src)))`, `dest != src`) is no longer an owner, so it keeps
no destructor (copy chains collapse to their final destination). This is the
schedule-side counterpart of the gate's `aliased_into_destroyed` exemption.

**Measured result: still two `GATE-REC-DROP` rows and still `0xc0000374`.** The
literal's dataflow is therefore not the `Assign(dest, Copy(src))` shape the rule keys
on — the array value reaches the binding through some other path, which was not
identified. Both the rule and the re-enabled literal were therefore **reverted**:
`src/nll.rs` is byte-clean of the experiment (`grep handed_over` → nothing), the
fail-closed diagnostic is back, and the baseline is unchanged (1775 / 28, diff 0;
12 cells pass).

**Conclusion for the next attempt:** stop guessing the shape — start by making the
literal's MIR visible. `--dump-before` (added in this session) writes the shipping MIR
*as lowered*, but it is only reachable when the literal compiles, so the instrument
must be a temporary `cfg(debug_assertions)` dump or a debug flag that runs before the
fail-closed diagnostic. With the real MIR of `متغير م = [1, 2, 3]` in hand, the owning
temp and its actual copy/goto path become visible, and both candidate fixes (bind in
the destination slot, or suppress the temporary's destructor) can be chosen by
evidence instead of by model.
---

## 11. F6-a FIXED — the second owner came from ARRAY INDEXING, not from the literal

Section 10 ended by asking for the literal's real MIR instead of another model. The
`--dump-before` hook that this session added turned out to work **even with the
fail-closed diagnostic**, because it fires inside `generate_mir_from_program` before
the driver checks for errors. One dump settled it.

### 11.1 What the MIR actually showed

```
locals: [0] name=Some("م") ty=18(Array)   ← written directly by shahin_array_new
        [1] name=None        ty=18(Array)   ← never written by the literal at all
        [2] name=None        ty=0(Number)

block 0: StorageLive(0) ... Call shahin_array_new(3) -> Local{0}
block 1..3: Call shahin_array_set(Copy(Local{0}), i, e)
block 4: Assign(Local{1}, Use(Array, Copy(Local{0})))   ← THE SECOND OWNER
         Call shahin_array_get(Copy(Local{1}), 0) -> Local{2}
block 6: Drop(Local{1}) ; Drop(Local{0})
```

The literal had **already** been building in place. Local 1 — the anonymous Array
local with its own destructor — came from `lower_index_expression`, which copied the
array operand into a fresh Array-typed local before calling `shahin_array_get`
("store array in a local"). For an owning type that copy is a second owner:
`insert_automatic_drops` inserts one destructor per drop-owning local, so `م[0]`
freed the handle twice, while the gate — which validates each LOCAL exactly once —
reported Accept. **Every array index was a double free**, not just the literal.

### 11.2 The fix

`Terminator::Call::args` takes `Operand`s, so the temporary was never needed: the
array operand is now passed straight through.

```rust
args: vec![left_op, idx_op],   // was: vec![Copy(left_tid, array_place), idx_op]
```

### 11.3 Verification

| check | result |
|---|---|
| MIR drop records for `متغير م = [1,2,3]; اطبع(م[0])` | **1** (was 2) |
| that program, end to end | **exit 0**, prints `1` (was `0xc0000374` + `1`) |
| literal + index inside a loop (`لكل i من 0 إلى 2 { متغير م = [1,2]; اطبع(م[0]) }`) | **exit 0**, prints `1` three times |
| documented runtime idiom (`مصفوفة_جديده/عين/احصل`) | exit 0, prints `7` (unchanged) |
| `cargo test --lib` | **1775 passed / 28 failed / 7 ignored**, 28 names diff = 0 |
| ownership cells | **12 / 12** |
| pinned cell | `d4_array_literal_binding_is_accepted` restored to **Accept** (its exit criterion, satisfied) |

Three defects were closed at this point, and they were distinguishable only by
measurement: the optimizer's projected-store fold (D4), the missing `ArrayLiteral`
inference arm (8.1), and this second-owner copy (11.2).

### 11.4 Lesson recorded

Both wrong turns in sections 8-10 came from reasoning about *how the lowering must
work* instead of reading the MIR. The dump cost one command and answered in one look.
`--dump-before` / `--dump-after` (added in this session, previously dead flags) are
now the first tool for any lowering question.
### 11.5 Newly reachable: F7 — string-returning functions emit a mismatched `ret`

With the runtime-name table unified (7.1), two string-return probes that the gate used
to REJECT now reach code generation:

| program | before 7.1 | now |
|---|---|---|
| `d3_call_bind` | `[OWNERSHIP GATE] REJECT` (missing ownership signature) | gate **Accept**, then `llc`: `value doesn't match function result type 'i32'` — `ret i8* %result` in an `i32` function |
| `c06_call_string` | Reject | gate **Accept**, same `llc` failure |

This is **not a regression** — it is a defect that was previously masked by the gate
rejection (checked by running the pre-fix binary, which stops at
`[OWNERSHIP GATE] REJECT`). New item: **F7 — a function whose return type is `نص` is
declared `i32` in the IR while the body returns `i8*`**, so any string-returning
function fails at `llc`.

### 11.6 Scope note

The 648-file corpus sweep was started for this change but **not completed** (it was
still running after ~25 minutes and was stopped). The regression evidence for 11.2 is
therefore: the lib suite (1775 / 28, diff 0), the 12 ownership cells, and a 12-program
probe set (all `Accept`; the two non-zero exits are F7, not the gate). A full sweep
remains to be run before F6-a is declared closed at corpus scale.
---

## 12. F7 FIXED — the `@main` wrapper returned the callee's type

`src/mir_to_ir.rs::add_main_wrapper` always emits `define i32 @main()` and branches on
the entry function's return type. The `i64`, struct (`sret`) and `void` cases were
handled; the **fallback branch returned the callee's own type**:

```llvm
%result = call i8* @entry()
ret i8* %result          ; inside `define i32 @main()`
```

llc rejects that (`value doesn't match function result type 'i32'`), so **any program
whose entry returns `نص` could not be compiled at all**. The fallback now returns
`i32` for the integer case and, for anything else (pointer/float), keeps the call and
reports success — a pointer is not a meaningful exit code:

```rust
.push(if call_return_type == "i32" {
    format!("  ret {} %result", call_return_type)
} else {
    "  ret i32 0".to_string()
});
```

### Verification

| program | before | after |
|---|---|---|
| `دالة الرئيسيه() -> نص { اطبع_نص("أ"); ارجع "ب" }` (entry returns `نص`) | `llc: value doesn't match function result type 'i32'` | **exit 0**, prints `أ` |
| `دالة اسم() -> نص { ارجع "أ" }` + `متغير س = اسم(); اطبع_نص(س)` | gate Reject (`E30003` before 7.1), then llc failure | **exit 0**, gate Accept |
| `d3_call_bind` (probe that exposed F7) | llc failure | **exit 0** |
| `c06_call_string` | llc failure | **exit 0** |
| `cargo test --lib` | — | **1775 / 28 / 7**, 28 names diff = 0 |
| ownership cells | — | **12 / 12** |

Note: returning a string *without* binding it at the call site is still (correctly)
rejected by the gate — `OGA-DROP-MISSING-DROP` on the returned value that nobody owns:
```shahin
دالة الرئيسيه() { اطبع_نص(اسم()) }   // -> Reject: missing drop: local 0
```
That is the ownership model working, not an F7 artefact.