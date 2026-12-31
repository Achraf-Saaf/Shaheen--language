# M1 — "The Executable Canyon": Capstone Closure Evidence Report (R3)

**Status:** OPEN / RECOVERY — buildability restored, first real baseline established,
DoD-6 **CLOSED** (with a mutation-proven regression gate).
DoD-2 **AUTHORIZED as M1-ABI-AUTHORITY**; A.1 reconnaissance complete, A.2–A.5 not yet
landed — see `decisions/M1_VOID_ABI_ROOT_CAUSE_R0.md` §7.
DoD-3 NOT MET, DoD-7 BASELINE ESTABLISHED (61 known failures),
Driver→capstone E2E still FAILED. I11 remains LOCKED. **No commits were made.**

**Disk:** M1 runs entirely on **A:** (55.12 GB free) — unblocked. The C: volume is a
separate OS-headroom concern, **out of M1 scope**; safe non-elevated cleanup reclaimed
~1.6 GB (0.69 → 2.83 GB). `NeatDM\1` and `opencode.db` were **not** touched, per
directive. Further C: gains need elevated DISM/Storage Sense.

**Date:** 2026-09-28
**Author:** Compiler Engineer (opencode)
**History:** R1 (2026-09-26) — retracted, numbers did not reproduce.
R2 — DoD 1–8 re-verified; several items found false.
**R3 (this revision)** — M1-RECOVERY-1 (restore buildability) complete; DoD-6 closed;
M1-RECOVERY-2 (void/ABI source-of-truth analysis) complete; A.1 reconnaissance complete.

---

## 0-A. M1-RECOVERY-1 — Restore Buildability (COMPLETE)

Leadership ordered buildability before any void-ABI work, because `void inference`
sits downstream of `type_inference`. Sequence was followed.

### The 16 errors, precisely identified

| # | Code | Count | Location | Root cause |
|---|------|-------|----------|------------|
| 1 | E0063 | 12 | `src/type_inference/constraint_gen.rs` lines 1095, 1404, 1405, 1551, 1608, 1630, 1779, 1788, 2060, 2132, 2448, 2470 | `cfg(test)` synthetic AST builders omit `type_annotation` after the field was added to `Node::LetStatement` |
| 2 | E0599 | 2 | `src/arena_to_mir.rs:1664,1668` | `#[cfg(test)]` "legacy" match arms over `InstantiationTarget::FunctionName` / `TypeName`, variants deleted by the identity (I9) migration |
| 3 | E0609 | 2 | `src/type_inference/integration_gates.rs:169,230` | assertions read `result.type_terms`, a field that no longer exists on `GenResult` |

### Fixes, and why each is architecturally consistent (not a compatibility patch)

- **E0063 → `type_annotation: None`.** `ast_arena::Node::LetStatement` declares
  `type_annotation: Option<NodeId>`; production `convert.rs:96` passes `None` for an
  un-annotated `متغير`. All 12 sites are `cfg(test)` builders for un-annotated lets,
  so `None` is the faithful value. 12 sites patched, 0 remain without the field.
- **E0599 → arms deleted.** `semantic_arena::InstantiationTarget` has exactly two
  variants, `Type(CanonicalTypeId)` and `Function(CanonicalFunctionId)`. The
  canonical arms above already perform name extraction, so the name-based arms were
  dead over removed variants. Re-adding them would regress the identity architecture;
  deleting them restores it.
- **E0609 → `result.node_types`.** `GenResult` exposes `constraints`, `node_types`,
  `function_sigs`, `struct_fields`, `enum_variants`, `variable_names`,
  `variable_types`. The assertion intent is "generation produced types";
  `node_types: HashMap<NodeId, TypeTerm>` is that map.

### Result

`cargo test --lib --no-run` → **exit 0**, `Finished test profile in 1m 15s`.
`e19` 9/9 and `c44` 25/25 re-verified green after the fixes (no regression).

---

## 0-B. Clean baseline (first time ever obtainable)

`cargo test --lib --jobs 2` → **1626 passed / 61 failed / 7 ignored** (3.66s, exit 101).

| Group | Failures | Scope judgement |
|-------|----------|-----------------|
| `ownership_gate::tests` | **58** | Frozen Ownership Gate — explicitly out of M1 scope. Newly *visible*, not newly *caused*. |
| `lexer_audit` | **2** | `test_arabic_in_context`, `test_arabic_english_mixed`. **M1-relevant** — see §0-C. |
| `arena_to_mir::tests` | **1** | `test_i8_3_trait_bound_accepts_valid_impl` — asserts on `semantic.instantiation_requests` *before* `ArenaToMir::new`, so it is in the semantic generic-instantiation path (I8/I9 identity+inference, I11-locked), not the Option/Result path. Newly discovered, not demonstrably caused by this session's work; no controlled A/B was possible because the lib target previously did not compile. |

This baseline supersedes R1's claimed "lib 1792 passed / 2 failed", which was never
reproducible: the lib target could not compile at all.

---

## 0-C. Root-cause finding behind `lexer_audit` and driver-reachability

Spelling census across the tree (`.rs` + `.sha`):

| Spelling | Occurrences |
|----------|-------------|
| `نتيجة` (ta-marbuta) | **1201** |
| `نتيجه` (ha) | 148 |
| `خيار` | 220 |
| `اختياري` | 49 |

The implementation registers the built-in Result type as **`نتيجه`** (ha) —
`src/semantic_arena.rs` (8), `src/lexer.rs` keyword table (1), `src/parser.rs` (1),
`src/arena_to_mir.rs` (6), `src/mir_to_ir.rs` (3), `src/semantic/mod.rs` (2) — while the
dominant spelling in the tree is **`نتيجة`**.

Because the lexer normalizes ta-marbuta to ha, the extremely common Arabic word `نتيجة`
collides with the reserved keyword and is lexed as `Type("نتيجه")` instead of an
identifier. That is exactly what both `lexer_audit` failures assert against
(`src/lexer_audit.rs:512`, `:597`).

This is the same class of defect as the `لا_شئ` vs `لا_شيء` variant-spelling split, and
it is on the critical path for **capstone driver-reachability**: the AST stage reports
`خيار<عدد>` against `اختياري[عدد]`, and `نتيجة` is unusable as an identifier. It is
M1 Option/Result scope and must be resolved before the capstones can run through the
real driver. Not yet fixed.

---


## 0. Why this report exists

R1 asserted DoD-2 and DoD-6 "Closed" and quoted specific suite counts
(`lib 1792/2`, `ownership gate 88/0`, `e2e halt 4/0`, capstone `4/4 via driver`).
Every one of those claims was re-run against the current tree and **failed to
reproduce**. This report replaces the numbers with what was actually observed on
2026-09-28, and marks the items that are genuinely not met.

Environment used for every run below:

- Driver: `A:\wtd\wtd\target\debug\shahin.exe` (rebuilt 2026-09-28 07:51:58)
- `SHAHIN_LLVM_PREFIX=A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc`
- `SHAHIN_W64DEVKIT=A:\wtd\wtd\w64devkit`
- `PATH` prefixed with `A:\wtd\wtd\w64devkit\bin;C:\msys64\mingw64\bin`
- `cargo ... --jobs 2`
- Host target `x86_64-pc-windows-gnu`; the `msvc` std is not installed.

---

## 1. DoD 1–8 status

| DoD | Item | Status | Observed evidence |
|-----|------|--------|-------------------|
| 1 | `Rvalue::Cast` lowers to legal LLVM IR | **Verified-by-absence (holds)** | In project `src/` (excluding vendored `rust-1.94.1/`) all 34 `Rvalue::Cast` sites are consumer/visitor match arms (`mir_to_ir.rs:4385`, `nll.rs`, `ssa.rs`, `def_use.rs`, `mir_validator.rs`, …). No site constructs one, so no reachable producer exists. |
| 2 | Void functions emit `void`/`ret void`; decl/call/definition agree; **no `i64` forgery** | **NOT MET — root cause now identified** | Authoritative probe `tests/m1_capstones/probe_void_agree.sha` emits `define i64 @w_foo()` with `ret i64 0` for a function declared with no return type, and calls the void `اطبع` as `call i64 @اطبع(i64 7)`. Both are the forbidden forgery / disagreement. **M1-RECOVERY-2 analysis is complete: this is three layered defects, not one**, each isolation-proven — (C) `mir_to_ir.rs:2023-2041` skips `Return { value: None }` and guesses the literal `"i64"`; (B) `constraint_gen.rs:504-505` gives every call a fresh unconstrained var and `function_sigs` is **write-only** (inserted `:761`, never read); (A) `ast_to_mir.rs:5758` cannot resolve the `اطبع_عدد` builtin and types its call site `Number` while its definition is `void`. Empty-body probe proves (C) alone: inference says `Void`, backend emits `i64`. **Not implemented** — Parts A/B/C must land together, since fixing C alone trades one mismatch for another. See `decisions/M1_VOID_ABI_ROOT_CAUSE_R0.md`. See §3. |
| 3 | LLVM IR text byte-stable across runs | **Partially met** | Driver `--determinism --iterations 25` → `All Equal: true`, exit 0, AST/Norm/Semantic/MIR/Optimized/LLVM hashes all stable. Capstone executables reproduced byte-identically over 3 runs each (SHA-256 match). **However** the `golden/llvm/*` corpus is stale: `golden_test::golden_regression_llvm_tests` fails **15/15**, including Option-free programs such as `hello`, `arithmetic`, `boolean`. |
| 4 | Executable capstones green **and** run | **Partially met** | `e19_06` capstone compiles through the arena path, links, and runs with exact stdout `30\r\n-2\r\n25\r\n-4\r\n`; `c44_llvm_executable` is **25/25**. **But** the capstone does **not** run via the production driver — see §4. |
| 5 | e2e accept fixtures assert exit 0 with no manual env pre-setup | **Caveat stands** | Driver runs exit 0 for valid programs, but only with `SHAHIN_LLVM_PREFIX` / `SHAHIN_W64DEVKIT` / `PATH` set. Env sourcing is still required. |
| 6 | `mir-validate` runs exactly once per stage | **CLOSED — regression gate proven** | Was genuinely broken: `main.rs` ran the pass, tested `.errors.iter().any(\|_\| true)`, and then **ran it again** in both pipeline blocks (old lines 1673/1685 and 2207/2219). Each run result is now hoisted into a single `let pre_val` / `post_val`. `run_pass("mir-validate")` now occurs exactly 4× (pre + post per block), each bound to a local, and no `any(\|_\| true)` remains. New gate `tests/m1_dod6_pipeline_gate.rs` asserts this invariant (4 bound call sites, 2 `pre_val` + 2 `post_val`, at most one invocation per statement, guard string absent). **Gate proven non-vacuous by mutation test**: reintroducing `.any(\|_\| true)` at line 1675 makes it FAIL (exit 101, `dod6_no_validation_stage_reinvokes_the_pass ... FAILED`); reverting restores 2/2. `main.rs` verified byte-identical to pre-mutation (SHA-256 `C584138E...5942E9AB`). `e19` 9/9 re-verified after revert. |
| 7 | Full regression thresholds (lib / ownership / e2e halt) | **BASELINE ESTABLISHED — thresholds still not met** | `cargo test --lib` now **compiles** (M1-RECOVERY-1, §0-A) and yields the first real baseline: **1626 passed / 61 failed / 7 ignored**, exit 101. Breakdown: **58** `ownership_gate` (frozen gate, out of M1 scope), **2** `lexer_audit` (M1-relevant, §0-C), **1** `arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl` (asserts on `semantic.instantiation_requests` *before* `ArenaToMir::new`, so it sits in the semantic generic-instantiation path, I11-locked). R1's "1792 passed / 2 failed" was never reproducible — the lib target could not compile. `ownership_gate_e2e_halt` remains **1 passed / 3 failed**. |
| 8 | Evidence report; no commits | **This file** | Delivered. Nothing committed. |

---

## 2. Capstone evidence (byte-exact, fresh)

`tests/e19_option_result_contract.rs` is the authoritative anchor. All three
executables were built by the passing suite and then executed directly for byte capture.

| Program | stdout bytes | hex | exit |
|---------|--------------|-----|------|
| e19 capstone (`CAPSTONE_PROGRAM`) | `30\r\n-2\r\n25\r\n-4\r\n` (16 B) | `33 30 0d 0a 2d 32 0d 0a 32 35 0d 0a 2d 34 0d 0a` | 0 |
| e19 option (`OPTION_PROGRAM`) | `42\r\n0\r\n` (7 B) | `34 32 0d 0a 30 0d 0a` | 0 |
| e19 result (`RESULT_PROGRAM`) | `5\r\n-7\r\n` (7 B) | `35 0d 0a 2d 37 0d 0a` | 0 |

Capstone SHA-256: `511D22B8637E024FB4B6C0AD7B3C50382AD7802C655D2CF89E021037E46FC652`

Forbidden arms `-1` (Option-none on a `بعض` path) and `-3` (Result-fail on a `نجاح`
path) are absent from capstone output, and `e19_06` asserts their absence explicitly.

**Determinism:** three consecutive runs of each executable produced byte-identical
output (SHA-256 identical for all three programs).

`tests/m1_capstones/capstone_e19_06_full.sha` was verified to be content-identical to
the test's `CAPSTONE_PROGRAM` constant (875 vs 877 bytes; identical after newline
normalization). The other `.sha` files in that directory are program **sources**,
not hashes.

---

## 3. DoD-2 defect detail (blocking)

`tests/m1_capstones/probe_void_agree.sha`:

```
دالة foo() {
    اطبع_عدد(7)
    اطبع(9)
}

دالة main() -> عدد {
    foo()
    ارجع 0
}
```

Driver exit 0, executable produced, exe exit 0, stdout `7\r\n9\r\n` — but the IR is:

```llvm
define void @w_x627x637x628x639_x639x62fx62f(i64 %value) {   ; اطبع  — correctly void
call void @print_i64(i64 %value)
ret void
}
define i64 @w_foo() {                                        ; DEFECT 1: i64 forgery
%tmp_1 = call i64 @w_x627x637x628x639_x639x62fx62f(i64 7)   ; DEFECT 2: void callee called as i64
call void @print_i64(i64 9)
ret i64 0
}
define i64 @shahin_main() {
%tmp_1 = call i64 @w_foo()                                   ; agrees with the forged i64
ret i64 0
}
```

1. **i64 forgery** — `foo()` is declared with no return type (void) but is emitted
   `define i64` with `ret i64 0`.
2. **decl/call/definition disagreement** — the callee `اطبع` is `define void`, yet the
   call site is `call i64 @اطبع(i64 7)`.

The program still prints `7 9` and exits 0 only because `main` discards the forged
value; the ABI mismatch is currently benign by accident. Root cause: a function with
an omitted return type is not classified as arena-`Void` (the AST checker reports its
return type as `T0`), so `mir_to_ir` falls back to `i64`. **Not fixed this session** —
it requires a decision on void inference inside a type-inference subsystem that
currently does not compile (DoD-7).

---

## 4. DoD-4 driver gap (blocking)

The e19 suite drives `lexer → parser → normalize → convert → SemanticArena → MIR → LLVM`
directly and therefore **bypasses the driver's AST type-check stage**. Feeding the
identical capstone program to the production driver fails:

```
[errorE20003] تضارب في الأنواع: خيار<عدد> لا يتطابق مع اختياري[عدد]
[errorE20003] نوع الإرجاع 'اختياري[عدد]' لا يتطابق مع نوع الدالة المذكور 'خيار<عدد>'
[errorE20001] المتغير 'عمر' غير معرّف
[errorE20001] المتغير 'ناتج' غير معرّف
driver exit=1
```

Two pre-existing classes, both in the AST type checker (not the arena/MIR path):

- The declared generic `خيار<عدد>` is normalized to an internal `اختياري[عدد]` spelling
  that never unifies with the source spelling.
- `طابق` pattern binders (`عمر`, `ناتج`) are never bound in the AST scope table.

Consequence: the four root fixtures `capstone_some.sh`, `capstone_none.sh`,
`capstone_result_success.sh`, `capstone_result_fail.sh` (deleted in cleanup commit e25a6a0c) **do not compile** today, and
the driver has no executable-emission flag (it always writes `output.exe` into the CWD
and ignores `-o`). R1's "capstone suite 4/4 exact via driver" is retracted.

A program that avoids Option/Result *does* run end-to-end through the driver
(probe → `output.exe` → exit 0 → `7\r\n9\r\n`), so the driver chain itself is intact.

---

## 5. Option/Result implementation (M1 fix-package)

Layout implemented in `src/arena_to_mir.rs` + `src/mir_to_ir.rs`:

- Option `{ i64 tag, T }` — `بعض` = 0, `لا_شيء` = 1
- Result `{ i64 tag, T, E }` — `نجاح` = 0, `فشل` = 1
- `Node::OptionalValue` lowers both constructors; `نجاح(x)` / `فشل(y)` are intercepted
  as Result constructors rather than unresolved calls.
- Constructor locals use the **declared return `TypeId`**: `lookup_type_id_by_name("خيار<عدد>")`
  returns `None` in the semantic arena, so name lookup cannot be used.
- Match patterns resolve concrete `enum_خيار<…>` / `enum_نتيجه<…>` instance names and
  bind variant-specific `data<N>` slots (`data0` for payloads, `data1` for Result `E`).
- The parser spells the None pattern `لا_شئ` while source uses `لا_شيء`; built-in
  discriminants are normalized across both spellings.
- `Rvalue::Cast` is never produced (see DoD-1), so the tagged aggregates reach llc
  without a cast obligation.

---

## 6. Regression notes

- `e19_option_result_contract`: **9 passed / 0 failed** (fresh, 3.49s).
- `c44_llvm_executable`: **25 passed / 0 failed** (fresh).
- `c54_enums` 5/5, `zz_c5_vs_optional` 1/1, `g9_array_parity_gates` 8/8 — green.
- The `g6` / `g7` / `g8` if-let and pattern gate suites fail, but they call only
  `shahin::check()`, which stops after the semantic stage and never reaches the
  MIR/LLVM code touched here. `test_arena_e2e`'s 2 failures are for-loop tests;
  `e15`'s 4 failures are generic arity/recursion-guard/signature tests. None are
  Option/Result paths.
- `golden_regression_llvm_tests` fails 15/15 including Option-free programs — the
  checked-in goldens are globally stale relative to the current tree.
- A full per-target integration sweep was attempted but disk exhaustion (7 GB, later
  1.3 GB, free) truncated it, so `BUILD-FAIL` entries from the second half of that sweep
  are unreliable and are not reported as evidence.

---

## 7. Conclusion

M1's Option/Result capstone is **genuinely green and reproducible** through the arena →
MIR → LLVM → llc → executable path: exact stdout `30 / -2 / 25 / -4`, no wrong arms,
byte-stable across runs, with `c44` 25/25 and the e19 anchor 9/9.

Three things are **not** true and are recorded as such rather than claimed closed:

1. **DoD-2 fails** — a void user function is forged as `i64`, and a void callee is
   called as `i64`.
2. **DoD-7 cannot be verified** — the lib test target does not compile (16 pre-existing
   errors), and `ownership_gate_e2e_halt` is 1/3 rather than 4/0.
3. **The capstone is not driver-reachable** — the AST type-check stage rejects every
   Option/Result program, so the four root capstone fixtures do not compile.

DoD-6, previously mis-reported as closed, was in fact broken and **was fixed this
session**. Nothing was committed.
