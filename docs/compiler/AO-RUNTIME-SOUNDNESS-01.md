# AO-RUNTIME-SOUNDNESS-01 — the missing instrument, and the two live soundness defects it found

*Status:* **instrument built and run; two real defects found and diagnosed; fixes NOT started.**
*Prepared:* 2026-10-17.
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · HEAD `df1efa2` · no `git add/commit/reset/stash`.
*Scope:* measurement only. No language, ownership-rule or semantic change; no corpus policy change.

---

## 1. Why this instrument exists

Every double free found in this whole engagement was **invisible at MIR level** and showed up
only as `STATUS_HEAP_CORRUPTION (0xc0000374)` when the produced executable ran:

| defect | how it appeared |
|---|---|
| the array-index temporary (`F6-a`) | IR was valid; MIR said "one drop per local"; running the exe corrupted the heap |
| the array-literal temporary | same |
| `D1` (LICM hoist) | the gate *rejected* it — the one case the gate did see |

A gate-only audit therefore cannot answer "is the produced program sound?". This sweep does:
for **every** file in the recorded corpus it compiles **and runs**, then classifies.

## 2. The instrument

`target/d1-evidence/runtime_sweep.ps1` — not part of the repo, in the gitignored evidence dir.

* **Population:** the *recorded* corpus list `target/d1-evidence/all_files.txt` (648 files).
  Measured: walking the tree instead yields **3537 rows**, because duplicate copies outside
  the recorded corpus exist (e.g. the `2\` tree) — the first attempt did exactly that and was
  discarded. A population must be the known one.
* **Isolation:** each file runs in its own working directory under `target\run-sweep\dN`,
  because the compiler writes `output.exe`/`output.exe.ll` into its CWD.
* **Toolchain:** passed through the environment (`SHAHIN_LLVM_PREFIX`, `SHAHIN_W64DEVKIT`),
  so the CWD is irrelevant. **`TMP`/`TEMP` must point inside the workspace** (`target\tmp`):
  `A:\Temp` and `%LOCALAPPDATA%\Temp` are both denied to `gcc`, which surfaces as
  `Runtime compilation failed: Cannot create temporary file`.
* **Classification** (ASCII anchors only, so encoding cannot corrupt the result):
  `GATE-REJECT` · `GATE-UNAVAILABLE` · `PRE-GATE` · `HEAP-CORRUPTION` (`0xc0000374`) ·
  `CODEGEN-RUNTIME` · `CODEGEN-LLC` · `CODEGEN-LINK` · `EXIT-NONZERO` · `TIMEOUT` · `CLEAN-RUN`.
* **Timeout:** 15 s per file; results are appended as produced, so a kill leaves usable data.

Smoke-tested before the full run: `hello.sha` → CLEAN-RUN, `idx.sha` → CLEAN-RUN,
`arr_std.sha` → CLEAN-RUN, `alias_arr.sha` → PRE-GATE (it is a use-after-move).

## 3. Result — 648 files, compiled **and run**

| category | count |
|---|---|
| `CLEAN-RUN` | **333** |
| `PRE-GATE` | **259** |
| `GATE-REJECT` | **25** |
| `EXIT-NONZERO` | **14** |
| `CODEGEN-LLC` | **14** |
| **`HEAP-CORRUPTION`** | **2** |
| `TIMEOUT` | 1 |
| unclassified | 1 |

Raw data: `target/d1-evidence/runtime_sweep648.txt`.

---

## 4. S1 — two accepted programs corrupt the heap; the cause is NOT a duplicate drop

| program | gate | runtime |
|---|---|---|
| `tests/b23_probe_ambig.sha` | **Accept** | `0xc0000374` |
| `tests/features/test_generics_enum.wtd` | **Accept** | `0xc0000374` |

Gate records for `b23_probe_ambig.sha` (`--dump-gate-records`) — **read to the end, this is the
correction that matters**:

```
[GATE-REC-DROP] place=Local { local: 1 } block=2 stmt=1                    retired: None      <- live
[GATE-REC-DROP] place=Local { local: 1 } block=5 stmt=u64::MAX             retired: Some(..)  <- RETIRED
[GATE-REC-DROP] place=Local { local: 1 } block=5 stmt=u64::MAX             retired: Some(..)  <- RETIRED
```

A first reading of these three records suggested "one local destroyed three times". **The
measurement refutes it:**

| fact | value |
|---|---|
| `Drop(` instructions in the shipping MIR (`--dump-after`) | **1** |
| `call void @shahin_free` sites in the emitted IR | **1** |
| records marked `retired` | **2 of 3** |

So the schedule destroys the value **once**; the two extra records are legitimately retired and
never reach codegen. The earlier "duplicate/triple drop" hypothesis was **wrong** and is recorded
here as a rejected hypothesis.

**What is established:** the program is accepted, an executable is produced, and the process
corrupts the heap — with a single `free`. Therefore the corruption comes from *what* is freed or
from a write elsewhere, not from *how many* drops there are. Candidate causes, none yet excluded:

1. the freed pointer is not a heap base (interior pointer, stack address, or a field offset);
2. a write out of bounds corrupts a neighbouring allocation, and the single `free` merely
   *reports* it;
3. the allocation was already released through another path not represented as a `Drop`
   (e.g. a runtime call with ownership semantics — `shahin_array_free`, `شاهين_str_copy`).

**Next package (S1-fix) must start from the IR, not from the records:** take the single free site
in `output.exe.ll`, walk back to what `%8` is (load from which place), and decide between (1) and
(2). The instrument stays as the acceptance gate: the two programs must move from
`HEAP-CORRUPTION` to `CLEAN-RUN`, and every fix must be pinned by a cell that fails on the parent
binary.
## 5. S2 — a compiler panic (exit 101) and 14 invalid-IR programs

* `test_auto_deref.sha` exits **101** with `exit=1`-style failure: exit code 101 is the Rust
  panic code, i.e. an **ICE**, not a user error. One program in 648.
* **14 `CODEGEN-LLC`** programs pass the gate and then produce IR that `llc` rejects
  (`precedence.sha`, `shadow_demo.sha`, `b23_probe_move.sha`, `test_match*.wtd`,
  `test_mono_three_types.wtd`, `ownership_valid_field_move.wtd`, `debt003_return_type.sha`,
  `G-043/086/110.sha`, `e01_hello_stdlib.sha`, …). This is a *code-generation* population, not
  an ownership population — it means "accepted means sound" is currently false for 14 more
  programs, for a different reason.
* **14 `EXIT-NONZERO`** are programs that ran and reported failure (`math.sha`,
  `partial_field_move.sha`, `valid_move.sha`, `array_borrow.sha`, …). Some may be genuinely
  failing test programs (they are probes), so each needs a look before being called a defect.

## 6. What this changes about "completing ownership"

The measurable definition of done can now be stated against data, not hope:

| criterion | now | target |
|---|---|---|
| `HEAP-CORRUPTION` under the sweep | **2** | 0 |
| `CODEGEN-LLC` among Accept programs | 14 | 0 (or explicitly documented) |
| compiler panics | 1 | 0 |
| gate `Reject`s triaged | **25 of 25** (see `AO-CORPUS-REJECT-25-TRIAGE-01.md`) | 25 of 25 |
| ownership-gate unit tests green | **0** (`cargo test --lib`: 1811 pass / 0 fail / 7 ignored) | 0 in the ownership subset |

The sweep is repeatable in ~6 minutes, so each future package can publish the same table and
the claim "ownership is closed" becomes a diff, not a promise.

## 7. Honest limits of this run

* It ran the **recorded 648-file corpus only**; the duplicate `2\` tree was excluded on purpose.
* `CLEAN-RUN` means "exited 0"; it does **not** mean the output was correct (no golden-output
  comparison exists in this instrument).
* Exit codes of programs that legitimately return a non-zero status were not distinguished from
  failures — flagged as needing triage (§5), not counted as defects.
* The classification depends on the driver printing its gate report; a program that crashes
  before that point is `PRE-GATE` by construction.
---

## 8. S1-fix: one of the two is FIXED, the other is diagnosed

### 8.1 `tests/b23_probe_ambig.sha` — FIXED

Source (9 lines): a struct with an owning `نص` field, and a branch that reassigns it:

```shahin
هيكل صندوق { محتوى: نص }
دالة الرئيسية(شرط: صحيح) -> عدد {
    متغير ص = صندوق { محتوى: "أ" }
    إذا (شرط) { ص.محتوى = "ب" }
    رجع 0
}
```

Pre-fix IR (`output.exe.ll`, verbatim):

```llvm
%5 = call i8* @shahin_strdup(i8* %4)   ; struct literal: correctly duplicated
...
%9 = getelementptr inbounds [3 x i8], [3 x i8]* @.str.1, i32 0, i32 0
store i8* %9, i8** %8                  ; field assignment: RAW pointer into .rdata
...
%12 = load i8* ... ; %13 = icmp eq null ; call void @shahin_free(i8* %12)   ; frees it
```

**Cause:** `generate_field_store_ir` stored a `Constant::String` operand directly
(`store i8* @.str.1, i8** %field`), while the *non-projected* `Rvalue::Use` path already
emitted `shahin_strdup` for string constants. The owning field therefore held a pointer into
read-only data, and the single destructor called `free` on it.

**Fix:** the projected (field) store now duplicates a string literal exactly like the
non-projected path does, so ownership of the field is real regardless of which slot receives
the value.

**Verification**

| check | before | after |
|---|---|---|
| `tests/b23_probe_ambig.sha` | `0xc0000374` | **CLEAN-RUN, exit 0** |
| IR for `ص.محتوى = "ب"` | `store @.str.1` | `getelementptr` + `call @shahin_strdup` + `store` |
| `tests/codegen_field_string_owner.rs` (new cell) | would fail on the parent binary | **passes** |
| 648-file sweep, `HEAP-CORRUPTION` | **2** | **1** |

### 8.2 `tests/features/test_generics_enum.wtd` — diagnosed, NOT fixed (S1b)

Source: an enum whose *other* variant carries a string; the bound variant carries a number:

```shahin
نوع نتيجة<ت> { نجاح(ت), فشل(نص) }
دالة الرئيسي() { متغير ن = نتيجة::نجاح(42); ارجع 0 }
```

IR (verbatim):

```llvm
%1 = alloca { i64, i64 }             ; { tag, payload }
store i64 42, i64* %payload          ; نجاح(42) -- a NUMBER in the payload slot
...
%6 = load i64, i64* %payload
%7 = inttoptr i64 %6 to i8*          ; 42 reinterpreted as a pointer
call void @shahin_free(i8* %7)       ; free((void*)42)  ->  0xc0000374
```

**Cause:** the enum's destructor frees the payload slot **without testing the tag**. When the
active variant carries a number, the number is converted to a pointer and freed.

**What the fix needs (S1b package):** a *conditional* destructor -- free only when the active
variant carries an owned payload -- which is the `DropStyle::Conditional` / kill-flag machinery
documented as "optional" in `AO-OWNERSHIP-DROP-SCHEDULE-D1-01` §3.5. **That item is therefore
not optional:** an untagged destructor is a live heap corruption. Recorded as evidence for
promoting D2-B from optional to required.

### 8.3 Instrument limitation found and fixed

The before/after per-file comparison was **invalid**: rows were keyed by basename, and the
corpus contains many files with the same basename (`source.sha` appears ~25 times in different
directories), so the flip list paired unrelated files. The instrument now records the
**path relative to the workspace root**. Category *totals* were unaffected and remain the valid
comparison:

| category | before | after |
|---|---|---|
| CLEAN-RUN | 333 | **334** |
| PRE-GATE | 259 | 259 |
| GATE-REJECT | 25 | 25 |
| EXIT-NONZERO | 14 | 15 |
| CODEGEN-LLC | 14 | 14 |
| **HEAP-CORRUPTION** | **2** | **1** |
| TIMEOUT | 1 | 0 |

`PRE-GATE`, `GATE-REJECT` and `CODEGEN-LLC` are unchanged, so the fix added no front-end or
codegen regression.

### 8.4 Regression status

`cargo test --lib` = **1774 passed / 30 failed / 7 ignored**: the 28 baseline names are all
present, plus the two known environment-sensitive resolver tests
(`qamar::compile::tests::*`, which fail only because `TMP` must live inside the workspace for
`gcc` to work -- see §2). The new cell target passes.
---

## 9. S1b fix — the enum destructor now tests the discriminant

### 9.1 Cause (from the IR, verbatim pre-fix)

```llvm
%1 = alloca { i64, i64 }          ; { discriminant, payload }
store i64 42, i64* %payload       ; نجاح(42) -- the payload is a NUMBER
...
%6 = load i64, i64* %payload
%7 = inttoptr i64 %6 to i8*       ; 42 reinterpreted as a pointer
call void @shahin_free(i8* %7)    ; free((void*)42)  ->  0xc0000374
```

`emit_field_drops`'s `ShahinType::Enum` arm said *"Simplified: drop the data portion as a
pointer"* and freed the payload slot unconditionally. For a variant whose payload is numeric
the number became a pointer and was freed.

### 9.2 Fix

The arm now computes, from the enum's variant list, which **discriminants** carry an owned
payload (a payload type that `type_needs_null`), and emits:

* nothing at all when no variant owns a payload (nothing to destroy);
* the previous unconditional free when **every** variant owns one (no discrimination needed);
* otherwise a discriminant test combined with a non-null test:

```llvm
%8  = icmp ne i64 %6, 0                     ; payload not null
%10 = load i64, i64* %tag_ptr               ; active discriminant
%11 = icmp eq i64 %10, 1                    ; the text-carrying variant
%12 = and i1 %11, %8
br i1 %12, label %fdrop_free_13, label %fdrop_skip_13
fdrop_free_13:
call void @shahin_free(i8* %7)
store i64 0, i64* %payload
br label %fdrop_skip_13
fdrop_skip_13:
```

Note the middle case: an enum whose variants **all** own their payload keeps the exact previous
code path, so this change cannot regress them.

### 9.3 Verification

| check | before | after |
|---|---|---|
| `tests/features/test_generics_enum.wtd` | `0xc0000374` | **exit 0** |
| `tests/b23_probe_ambig.sha` (S1 fix) | `0xc0000374` | **exit 0** (unchanged) |
| `tests/codegen_enum_payload_owner.rs` (new cell) | would fail on the parent binary | **passes** |
| `tests/codegen_field_string_owner.rs` (S1 cell) | — | **passes** |
| `cargo test --lib` | 28 baseline failures | **1774 passed / 30 failed / 7 ignored** = the 28 baseline names + the two known `qamar::compile::tests::*` environment artefacts |

### 9.4 The sweep after both fixes — 648 files, same instrument

| category | before | after S1 | after S1b |
|---|---|---|---|
| `CLEAN-RUN` | 333 | 334 | **335** |
| `PRE-GATE` | 259 | 259 | 259 |
| `GATE-REJECT` | 25 | 25 | 25 |
| `EXIT-NONZERO` | 14 | 15 | 15 |
| `CODEGEN-LLC` | 14 | 14 | 14 |
| **`HEAP-CORRUPTION`** | **2** | **1** | **0** |

**Zero programs corrupt the heap across the recorded corpus.**

Honest reading of the row that moved: one of the two repaired programs now *runs* and exits
non-zero instead of corrupting the heap (categories `HEAP-CORRUPTION` → `EXIT-NONZERO`), so
"no longer unsound" does not yet mean "produces the intended output". `PRE-GATE`,
`GATE-REJECT` and `CODEGEN-LLC` are untouched, so neither fix caused a front-end or codegen
regression.

### 9.5 Consequence for the plan

This closes **S1**. The remaining runtime-soundness queue is now:

| id | item | count |
|---|---|---|
| S3 | accepted programs whose IR `llc` rejects | **14** |
| S4 | compiler panic (`exit 101`) | **1** |
| S5 | `EXIT-NONZERO` programs needing triage (defect vs intentional failure) | 15 |
| — | `HEAP-CORRUPTION` | **0** |

And a plan correction: **D2-B is no longer optional.** §9.2 shows a *tagged* destructor is
required for enums with mixed payloads; the kill-flag machinery documented as "optional" in
`AO-OWNERSHIP-DROP-SCHEDULE-D1-01` §3.5 is what generalises this to drop flags, and should be
promoted from optional to required.
---

## 10. S4 — the compiler panic: located, NOT fixed (and why the fix must not be a guess)

### 10.1 What panics

`tests/features/test_auto_deref.sha` (auto-deref through a `&نقطة`) exits **101**:

```
thread 'shahin-cli' panicked at src\mir_to_ir.rs:2223:17:
M1-ABI-AUTHORITY: no canonical return type recorded for function
Some("w_x646x642x637x629x23x627x62cx645x639") ...
```

That name decodes to `نقطة#اجمع` -- the **specialized impl method**, not a user function and not a
closure (`lower_closure_literal` names its functions `w_closure_N`).

The panic itself is a deliberate guard:

```rust
None => panic!("M1-ABI-AUTHORITY: no canonical return type recorded for function {:?}. \
                This is a compiler bug: MirFunction::return_type must be populated at MIR \
                construction ... Refusing to guess a return type.", mir.name)
```

So the *defect* is upstream: a `MirFunction` reached codegen with `return_type == None`.

### 10.2 What was ruled out (measured, not assumed)

| candidate producer | verdict |
|---|---|
| the six AST-carrier constructors (`ast_to_mir.rs:871, 1001, 1126, 1681, 1732, 3783`) | five set `return_type` unconditionally; the sixth is the closure path, which names functions `w_closure_N` -- not the panicking name |
| `lower_specialized_method` (the `#` producer, `:804`) | sets `mir.return_type` at `:971` and has **no early return** between `:804` and `:971` |
| the arena constructors (`arena_to_mir.rs:2026, 3642, 3842, 6495`) | the first three set it; `:6495` is the closure path |

So the `None` is either introduced **after** construction, or by a producer not yet identified.

### 10.3 Why no patch was applied

Every patch available at the panic site would have to *invent* a return type (`i64`, `void`, …),
which is exactly what the guard exists to prevent: inventing an ABI is how a wrong-type bug
becomes a silent miscompile. **A guessed fix here would be worse than the crash.**

### 10.4 The next step that is cheap and decisive

1. **Instrument the producer, not the consumer:** a temporary debug flag that prints every
   `MirFunction` whose `return_type` is `None` at the end of `generate_mir_from_program`, with
   its name and its `is_entry`/`returns_struct` flags. One run names the producer.
2. **Convert the panic into a reported diagnostic** (same message, same refusal to guess, but
   exit 1 with a diagnostic instead of a Rust panic). A compiler crash is a robustness defect
   even when the guard's intent is right; the message must reach the user through the normal
   channel.
3. Only then fix the producer, with a cell on `test_auto_deref.sha`.

### 10.5 Status

**S4 is not fixed.** The crash is reproducible, its exit code is `101`, its panic site is known,
and the producers have been narrowed but not identified. Recorded so the next round starts from
evidence rather than from a repeat of this search.
### 10.6 Sharpened by measurement (same session)

A producer-boundary instrument was added (`SHAHIN_DUMP_NONE_RETTYPE=1`, env-gated, no effect on
what compiles) that prints every `MirFunction` reaching the end of lowering with
`return_type == None`, together with `entry/priority/returns_struct/params/locals/blocks`. It
names the offender in one run:

```
[NONE-RETTYPE] fn=Some("w_x646x642x637x629x23x627x62cx645x639") entry=false priority=4294967295
               returns_struct=false params=1 locals=6 blocks=2
[NONE-RETTYPE] total=1
```

That is `نقطه#اجمع` with **one parameter (the receiver)** -- the impl-method lowering, not a
closure and not a top-level function.

Two attempts were then measured and **both were reverted**, because a fix must be evidence-backed:

| attempt | measurement | verdict |
|---|---|---|
| materialise the return type in the two `returns_struct` sites, `None => Void` | `test_auto_deref.sha` passed (no panic) but `b23_probe_ambig` started failing at `llc` with a return-type mismatch | **reverted** -- it forced `Void` onto a path whose functions do return values |
| same, narrowed to *declared* types only | `b23` green again, but `test_auto_deref.sha` still panics: the method's AST node evidently carries **no** declared return type | **reverted** -- no measured benefit |

So the sharpened conclusion is: **the impl method's AST node has no `return_type`**, and the type
exists only in the semantic layer (`function_return_types` / the arena's function registry). The
fix must therefore read the type from the registry, not from the node. Both experiments above are
recorded so the next attempt does not repeat them.

The cell `tests/codegen_method_return_type.rs` is committed as `#[ignore]` with this reason: it is
the **exit criterion** for S4, and it fails on the current binary (measured: exit 101).

Status: **S4 remains OPEN**, instrumented, narrowed to the registry, with the exit criterion
already in the tree. S1 and S1b remain FIXED and green.
### 10.7 Root cause pinned: the snapshot handed to codegen omits impl methods

The driver prints the semantic analysis of the failing program, and it says:

```
  ✓ تعريف تنفيذmethods لهيكل: نقطه (Normalized: نقطة)
    - طريقة: اجمع
    - نوع الإرجاع للطريقة اجمع: Number        <-- the analyzer KNOWS it
```

So the type exists. The question was how it fails to reach `MirToIr`. Measured next:

| probe | result |
|---|---|
| `mir.return_type` at the producer boundary | `None` (instrument, §10.6) |
| `self.function_return_types` (the snapshot passed to `generate_ir_from_mir`) keyed by the raw name | **miss** |
| the same, compared by sanitized name (both sanitizer spellings, with and without `_`) | **miss** |

Conclusion: the snapshot `analyzer.get_function_return_types_snapshot()` that the driver passes
into `generate_ir_from_mir` **does not contain impl-method entries**, even though the analyzer's
own analysis prints the type. The consumer-side fallback was implemented, measured (still a
panic), and **reverted** -- it cannot succeed while the entry is absent.

**The fix therefore lives in one place:** make the impl-method return type part of the snapshot
(or register it in the AST converter's `function_return_types` under the sanitized `#` name, as
`lower_specialized_method` already does for the generic case). Once that entry exists, the
exit-criterion cell `tests/codegen_method_return_type.rs` can be un-ignored and must pass.

Two sanitizer spellings were also documented here because they differ on `#` and caused one
measurement to be misinterpreted:

| producer | `Struct#method` becomes |
|---|---|
| `NameSanitizer::sanitize` | `w_…x629_x23_x627…` (underscore kept, `#` → `x23`) |
| `mir_to_ir::sanitize_name` | `w_…x629x23x627…` (no separator) |

**S4 VERIFIED (2026-10-30).** The `lower_impl_method` and
`lower_trait_method` producers now prefer an explicit AST return type, then
resolve an omitted annotation through `SemanticArena::lookup_struct_method_legacy`.
When found, they populate both `MirFunction::return_type` and the method-name
lookup entries used during call lowering. Missing or `Unknown` signatures are
left absent so the ABI guard still fails closed. The focused
`s4_impl_method_reaches_codegen_with_a_return_type` cell is enabled and passes.
The first run exposed a separate ownership rejection: non-Copy structs with only
scalar fields were classified as requiring destruction. `type_properties_for_kind`
now derives `is_drop` independently from `is_move` for structs and enums, and
keeps unresolved payloads conservative. The property regression
`semantic_arena::tests::move_only_aggregates_need_drop_only_when_a_field_needs_drop`
passes, as does the S4 end-to-end cell. A full `cargo test --lib` run reported
1,827 passed, 8 failed, and 7 ignored; the failures include known baseline array
and projected-borrow cases plus two toolchain-discovery tests affected by the
configured local toolchain. S4 is closed for the measured ABI panic case; this
does not close the separate ownership-program items listed in the living plan.
S1 and S1b remain FIXED and green.
