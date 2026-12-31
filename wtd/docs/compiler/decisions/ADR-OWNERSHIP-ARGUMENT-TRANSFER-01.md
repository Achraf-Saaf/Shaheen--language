# ADR-OWNERSHIP-ARGUMENT-TRANSFER-01 — A by-value call argument is a read, not a transfer

Status: **ACCEPTED — implemented and verified (2026-11-02).**
Date: 2026-11-02
Ratified contract this ADR documents: `AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` continuation 20 (2026-11-01)
Change class (`spec/04_ownership.md` §9.1): **C3 — Semantic Change** (alters move behavior at one call boundary)
Spec amended: `spec/04_ownership.md` §4.1, §4.2
Regression tests: `tests/golden/ownership/argument_read_is_legal.sha`, `tests/golden/ownership/error_function_transfer.sha`, `tests/ownsec_function_namespace.rs`
Certification: re-run recorded in §6 below.

---

## 1. Decision required

When the caller passes a **non-Copy value by value** —

```shahin
هيكل ملف { اسم: نص }
دالة استقبل(م: ملف) { اطبع(م.اسم) }
متغير أ = ملف { اسم: "س" }
استقبل(أ)
اطبع(أ.اسم)      // (1) legal or E30003?
```

— does the call **transfer ownership** of `أ` into `م`, invalidating `أ` at the call site (Rust-style), or is the argument a **read of caller memory** that leaves `أ` owned and usable?

`spec/04_ownership.md` §4.1/§4.2 answered "(1) is an error": *"Function arguments — Moved into function unless parameter is a reference."* Continuation 20's ratified parameter contract and the canonical move carrier both answer "read". The two cannot both be the source of truth, and the compiler was enforcing each of them in a different pass, which produced false `E30003` rejections. This ADR decides the question and aligns spec, carrier, front end and tests on one answer.

---

## 2. Evidence

### 2.1 The calling convention cannot support a caller-side transfer

A by-value aggregate parameter is lowered as a **bitwise copy of the caller's representation**. With a `نص` field the aggregate is `{ i8* }` — the callee receives a copy of the *pointer to the caller's heap allocation*:

```llvm
%0 = alloca { i8* }, align 8          ; caller's أ
%6 = load { i8* }, { i8* }* %0        ; by-value copy of the pointer
call i64 @استقبل({ i8* } %6)
```

(For an all-scalar struct the copy is the value itself — `call i64 @استقبل({ i64 } %6)` — so the caller's object is not even addressable by the callee.)

For the callee to *own* that copy it would have to free the pointee, i.e. free **caller memory**. Continuation 18/19 measured exactly that: crashes `0xc0000005` / `0xc0000374`, or false gate rejections `DBLFREE-R2` / `OGA-UAM-USE`. Continuation 20 therefore ratified the opposite rule, and that rule is what the backend implements:

> *"A by-value parameter is CALLER memory. The callee never nulls and never drops a parameter, whole or projected … Every owning destination fed from a parameter receives its OWN duplicate: a `strdup` for `نص`, a deep copy of the owned strings for an owned aggregate."*

If the callee never releases the value, the caller never lost it. A caller-side move record would then invalidate a variable whose memory is still owned and still valid — it is a **false move**, and rejecting a later use of it is a soundness-preserving but incorrect verdict.

### 2.2 The canonical move carrier has no call host

`SemanticArena::materialize_move_facts_ast` (`src/semantic_arena.rs:5170`) records `MoveFact`s for exactly three transfer hosts, and `ast_to_mir::lower_consuming_expression` (`src/ast_to_mir.rs:2690`) flips `Operand::Copy` → `Operand::Move` **only** where a fact exists:

| Host | Recorded? | Location |
|---|---|---|
| `=` assignment (infix) | yes | `src/semantic_arena.rs:~5580` |
| struct-literal field | yes | `src/semantic_arena.rs:~5600` |
| `رجع` return | yes | `src/semantic_arena.rs:~5610` |
| **call argument** | **no — the `CallExpression` arm only walks the arguments** | `src/semantic_arena.rs:5621-5627` |

Two passes were judging one transfer with two different rules: the shipping front end recorded an argument move (and rejected a later read with `E30003`), while the carrier that decides the lowered MIR recorded nothing, so the value was never consumed. The `--arena` path and the default path could not both be right.

### 2.3 Measured false rejection

`p_param` / `p_struct_param` / `callee_binds_param_then_caller_uses`: a callee reads its parameter, the caller reads the same variable afterwards, and the front end emitted `E30003` on the *caller's* line. Full ordering evidence is in `.temp/lead/p1/p_param.run.log` and `.before.out`.

### 2.4 The frozen contract's own invariants are satisfied by "read"

| Invariant | Under "argument is a read" |
|---|---|
| INV-MEM-02 single owner | holds — the caller remains the single owner; each duplicate the callee keeps is a distinct value with its own owner |
| INV-MEM-05 no use-after-move | holds — no move is recorded, so nothing is invalidated |
| INV-MEM-08 no leak | holds — the caller's exactly-once drop stays exactly-once; callee-owned destinations hold their own duplicates |
| INV-MEM-09 no double-free | holds — this is the reason the callee must not drop the parameter |

---

## 3. Options considered

- **A — keep the caller-side argument move** (spec §4.2 as written). Requires the callee to take ownership and drop the parameter, which frees caller memory under the current convention: unsound. Rejected.
- **B — implement true transfer**: add a Call host to the carrier, flip argument operands to `Move`, and null/own the destination in the callee. This is a real ABI change (the callee would need its own allocation, or the caller would have to hand over a heap slot), not a pass-local edit. Deferred: if the language ever wants a consuming call, it should be **explicit** (a dedicated "transfer" parameter annotation) rather than the default, so a new ADR should open for it.
- **C — declare a by-value argument a read of caller memory** (continuation 20's ratified rule, already what the carrier, the gate and the backend implement). Chosen.

---

## 4. Decision

**A by-value call argument is a READ of caller memory. It is not an ownership transfer.**

1. A call site records **no** move fact for its arguments; the argument expression is evaluated as a read, and a by-value argument may be reused, re-passed, borrowed and moved by the caller after the call.
2. The callee receives caller memory and **must not** null or drop a parameter, whole or projected; every owning destination the callee fills from a parameter gets its own duplicate.
3. The legal transfer hosts remain exactly three: `=` assignment, struct-literal field, and `رجع` return. A genuine release inside the callee — an explicit `تحرير(س)` on the parameter — stays `DBLFREE-RELEASE-U1` / `-R1` counter-evidence and still **Rejects**; this ADR does not weaken that verdict.
4. `نص` remains **Move** everywhere (`spec/04_ownership.md` §3.3, ADR-OWNERSHIP-COPY-AUTHORITY-01). "The argument is a read" is about the *call site*, not about the type: assigning or returning a `نص` still moves it.
5. An explicit, opt-in *consuming parameter* is **not** part of this decision. Adding one requires a new ADR and an ABI change.
6. **Rule 2 is enforced at the shipping front end too, and the host test is shared.** A `متغير` initializer or an assignment whose source is a by-value parameter records no transfer (`src/semantic/mod.rs`, `is_byval_param`); and the front end records a transfer only where the carrier does — a destination that is a bound identifier or a struct field (`src/semantic_arena.rs:5583-5596`). `أ[1] = ب` and `*ن = ب` therefore keep their source live: the runtime setter duplicates into the slot. Before this, the front end and the carrier disagreed on both counts and `دالة foo(س: نص) { متغير ص = س; اطبع_نص(س); }` was a false `E30003`.

---

## 5. Consequences

- `spec/04_ownership.md` §4.1 and the §4.2 "Function arguments" row are corrected (C3); the wording is the authority again, with this ADR as the trace.
- `tests/golden/ownership/error_function_transfer.sha` no longer demonstrates an argument move — it now pins **both halves** of the rule in one program: the call is a read, and a later real assignment move is still `E30003`.
- New golden `argument_read_is_legal.sha` (status `ok`) pins the positive half.
- The removal of the caller-side argument move also removes a place where the front end allocated ownership state per argument; internal `local_id` numbering in `--dump-gate-report` TRACE lines shifted accordingly (see §6), which is why the corpus gate log is not byte-identical even though every counter and the verdict are.

---

## 6. Verification (2026-11-02)

| Measurement | Result |
|---|---|
| `compiler/combined.sha --stop-after mir --dump-gate-report` | `verdict=Accept`; `moves_classified=41`, `uam_checked=41`, `false_move=0`, `false_copy=0`, `oga07=0`, `drop_sites_checked=191` `drop_gap=0` `drop_violation=0`, `dblfree_sites_checked=324` `dblfree_gap=0` `dblfree_violation=0` `dblfree_unanchored=0` — **identical to the pre-decision counters**; also `Accept` with `SHAHIN_NO_MIR_OPT=1`. Only difference vs the older full log: 39 TRACE lines whose `local_id` shifted by 2 (§5). |
| Soundness counter-evidence | `callee_frees_param`, `callee_frees_param_field` still `[OWNERSHIP GATE] REJECT` with `DBLFREE-RELEASE-U1` + `DBLFREE-RELEASE-R1`. |
| Accept-side probes | `p_param`, `p_struct_param`, `l1_str_param`, `gA_arg_read`, `callee_binds_param_then_caller_uses` → semantic success, no `E30003`. |
| `cargo test --lib` | 1942 passed / 0 failed / 7 ignored. |
| `cargo test --test test_golden_ownership` | 12 passed / 0 failed (incl. the two goldens above). |
| `cargo test --test ownsec_function_namespace` | 7 passed / 0 failed. |
| Re-measured after rule 6 (`src/semantic/mod.rs` parameter + host carve-out) | `ownership_ffi_pointer` **66/0**, `ownership_indexed_read_copy` **3/0**, `p0b_index_lvalue` **8/0**, `cli_1b_c2_record_sync` **4/0**, `ownership_adversarial` **8/0**, `ownsec_copy_move_authority` **12/0**, `cargo test --lib` **1942/0/7** — each measured with no other cargo job running. |
| Rule-2 probes | `دالة foo(س: نص) { متغير ص = س; اطبع_نص(س); }` Accept; `متغير ب = "ن"; ب = س; اطبع_نص(س)` Accept; `أ[1] = ب; اطبع(ب)` Accept with `false_move=0`; `متغير ب = أ; اطبع_نص(أ)` still `[errorE30003]`; `م[0].اسم = س; اطبع(س)` still `[errorE30003]` (field store is a host). |
| Gate instrument reachability | A program the front end rejects stops the build, so `--dump-gate-report` alone prints no `[GATE-REPORT]` line. The reject witnesses now run `--dump-gate-report --force`: `u2_witness` → `verdict=Reject`, `OGA-UAM status=Failed`, `uam_checked=1`, `false_move=0`, exit code 1. Both paths are asserted per cell (default path never Accepts). |
| Ownership-axis targets | **This row was withdrawn on 2026-11-02 (continuation 40).** It came from one combined `cargo test` log, and cargo interleaves the `test result:` lines of parallel test binaries, so the per-target attribution was wrong. Measured target by target in isolation, this decision's own front-end half was not yet implemented: `دالة foo(س: نص) { متغير ص = س; اطبع_نص(س); }` was rejected with `E30003`, i.e. a parameter-rooted *declaration initializer* was still recorded as a consumption. |

---

## 7. Follow-ups opened by this decision

1. **WP-D1** — the MIR/NLL pass reports the same semantic condition (`src/nll.rs:779`, `:1012`, `:1029`) as an English string with no span under code `E40001` (e.g. `l1_str_loop`), while the front end reports it in Arabic under `E30003`. One condition must have one code and one span.
2. **§4.3 partial moves** — `متغير ب = ع.اسم` for a `نص` field of a local struct: the carrier records a `StructField` host, the front end currently accepts a later read of `ع.اسم` (`l1_str_field_copy`). Decide and align.
3. **Explicit consuming parameters** — if the language wants a transferring call, specify the annotation, the ABI and the drop obligation in a new ADR.
