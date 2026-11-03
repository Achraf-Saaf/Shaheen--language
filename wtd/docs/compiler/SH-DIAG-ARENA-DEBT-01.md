# SH-DIAG-ARENA-DEBT-01 — Consolidated Read-Only Diagnosis

Status: **DIAGNOSIS COMPLETE — NO FIX STARTED**
Scope: SHA-256 verification; `--arena` ownership-record / verdict gap; four Debt-002 array test failures.
Date: 2026-10-28
Baseline: `milestone/i9.3` @ `df1efa2`
Mode: read-only for `--arena` and array paths. No source, test, or contract changes during diagnosis. No Git writes.

---

## 0. Classification legend

| Label | Meaning |
|---|---|
| **Proven** | Reproduced with a command/output in this report; the claim is about observed behavior or a directly readable code path. |
| **Unavailable** | The evidence is insufficient to decide the claim. It is not converted into Reject or Satisfied. |
| **Not Tested** | The case was not exercised in the current tree, or the harness cannot run it. |

A gate `Accept` is **not** treated as proof of semantic correctness. A gate `Reject` is **not** treated as proof of a defect.

---

## 1. Preflight and tree state

### 1.1 Repository

```
$ git rev-parse --abbrev-ref HEAD
milestone/i9.3
$ git rev-parse --short HEAD
df1efa2
$ git diff --stat -- wtd/Cargo.toml wtd/Cargo.lock
(empty)
```

`Cargo.toml` and `Cargo.lock` are clean against `HEAD`. No further restoration was needed or performed.

### 1.2 Working tree

The tree is heavily dirty from pre-existing WIP: at preflight, `git diff --stat` reported **72 files changed, 14430 insertions(+), 3172 deletions(-)** (plus deleted helper scripts). This diagnosis did **not** touch unrelated files.

Changes attributable to this work:

| File | State | Content |
|---|---|---|
| `wtd/src/certification_engine.rs` | `M` (+2/−1) | SHA-256 length-in-bits fix at line 1909 |
| `wtd/docs/compiler/SH-AUDIT-SHA256-LENGTH-ENCODING-FIX-01.md` | `??` | SHA fix report |
| `wtd/docs/compiler/SH-DIAG-ARENA-DEBT-01.md` | `??` | this report |

No staging, commit, push, merge, rebase, reset, clean, or stash was run.

### 1.3 Important current-tree fact: the lib test harness does not compile

A fresh `cargo test --lib` now fails at **compile time**, not at the four array assertions:

```
error[E0599]: no method named `contains` found for enum `Result<T, E>`
   --> src\mir_to_ir.rs:7959:20
   --> src\lib.rs:1132:20
   --> src\lib.rs:4138:20
   ...
error[E0277]: `Result<String, String>` doesn't implement `std::fmt::Display`
   --> src\mir_to_ir.rs:7989:40
...
error: could not compile `shahin` (lib test) due to 43 previous errors
EXITCODE=101
```

Root cause: an **unrelated WIP signature change** in `wtd/src/mir_to_ir.rs`:

```rust
// working tree (uncommitted)
pub fn generate_ir(&mut self, functions: &[MirFunction]) -> Result<String, String>
pub fn generate_ir_from_mir(...) -> Result<String, String>
pub fn generate_ir_from_mir_with_abi(...) -> Result<String, String>
```

The test call sites still treat the result as `String` (e.g. `lib.rs:4138: assert!(ir.contains("shahin_array_new"))`). This is **not** caused by the SHA fix and is outside the diagnosis scope.

Consequence for this report:

- The **historical** full-lib result is reproducible only from the saved log `A:\Temp\lib_test_ws.log` (run at 2026-10-25 15:17, before the signature change).
- The **current** tree cannot re-run the four array tests through the harness until that unrelated change is reconciled.
- The **semantic cause** of the four failures is still reproducible through the CLI (see §5.6).

Timeline that explains the discrepancy:

| Time | Event |
|---|---|
| 2026-10-25 15:17 | `cargo test --lib` with `TEMP` inside the workspace: **1830 passed / 4 failed / 7 ignored** (`lib_test_ws.log`) |
| 2026-10-25 15:58 | split diagnostic added to `semantic/mod.rs` (uncommitted) |
| 2026-10-25 21:02 | `mir_to_ir.rs` changed to `Result<String, String>` (uncommitted) |
| 2026-10-26 16:10 | current `target/debug/shahin.exe` built; CLI includes the split diagnostic |
| 2026-10-27 | current `cargo test --lib` fails to compile (43 errors) |

---

## 2. Executive summary

| # | Finding | Classification |
|---|---|---|
| A | SHA-256 length field is now in **bits**; all standard vectors and RFC 4231 HMAC vectors match. | **Proven fixed** (residual: regenerate pre-fix artifacts) |
| B | `--arena` accepts `ownership_invalid_use_after_move.wtd`; default rejects with `E30003`. Arena gate: `Accept`, `move_records=0`, `moves_classified=0`; executable prints `10`. | **Proven verdict divergence**; authoritative side **Unavailable** (spec §3.8 vs §4.1 vs test contract) |
| C | `ownership_valid_field_move.wtd`: default gate `Accept` with a projected move record, then the executable exits `0xC0000005` after printing `42`; `--arena` rejects pre-gate with “projection move غير مدعوم”. | Default: **Proven runtime failure**; arena guard is an intentional conservative rejection (**Proven**); exact IR cause **Unavailable** |
| D | `ownership_valid_split_borrow.wtd`: both paths gate `Accept`; expected runtime `1, 2`; default prints `1, 1`, arena prints the same large address twice. Default MIR places/deref are correct; arena MIR borrow targets are correct but the deref is missing (`use(copy(p))`). | **Proven runtime-value defect on both paths**; arena cause **Proven**; default cause **Unavailable** (downstream of MIR) |
| E | `ownership_invalid_field_after_move.wtd`: both reject; default via `E30003`, arena via MIR validation `Local 0 used after move at b0:5`; arena also reports `StorageLive count (2) differs from StorageDead count (4)`. | Verdict parity **Proven**; arena MIR well-formedness defect **Proven** |
| F | `ownership_valid_struct_move.wtd`: both accept and run; arena emits 4 drop records vs 2, including the moved local. | Record-set equivalence **Unavailable** (no fault observed, not proven equivalent) |
| G | `ownership_invalid_same_field_borrow.wtd`: both accept. | **Correct**, not a defect (`split_borrow_same_field_passes`: two shared borrows are legal) |
| H | Four `test_array_*` failures: bare `مصفوفة` expands to `مصفوفة[غير معروف]`; the guard is fail-closed and rejects raw access. Current diagnostic says the element type is unknown. | **Unavailable / missing type information**, not a proven resource-owning violation; harness re-run **Not Tested** (compile break) |

The `--arena` path is the priority. Its strongest finding is **B**: a verdict-level divergence caused upstream of the gate by a **Copy-classification conflict**, not by a missing gate check.

---

## 3. Workstream A — SHA-256 verification

### 3.1 The fix

`wtd/src/certification_engine.rs:1909`:

```rust
// SHA-256 length field is the message length in BITS, not bytes.
message.extend_from_slice(&((len as u64).wrapping_mul(8)).to_be_bytes());
```

FIPS 180-4 / RFC 6234 require the final 64-bit big-endian field to hold the message length in **bits**. The pre-fix code wrote bytes; the defect was invisible for `len == 0` (`0 * 8 == 0`), which is why `sha256("")` matched while every non-empty input was wrong.

### 3.2 Independent vectors

A probe linked against the real `libshahin.rlib` (`A:\Temp\sha_probe.rs`, built by `A:\Temp\build_sha_probe.ps1`) produced:

```
SHA empty    e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
SHA abc      ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
SHA 55a      9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318
SHA 56a      b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a
SHA 63a      7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34
SHA 64a      ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb
SHA 65a      635361c48bb9eab14198e76ea8ab7f1a41685d6ad62aa9146d301d4f17eb0ae0
SHA 1000a    41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3
HMAC rfc4231_1  b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7
HMAC rfc4231_2  5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843
RUN_EXIT=0
```

All values match Python `hashlib` / the published FIPS and RFC 4231 vectors, including the 55/56/63/64/65-byte padding boundaries and a multi-block 1000-byte input.

### 3.3 Test evidence

- `cargo test --lib ownership_gate`: **151 passed / 0 failed** (historical, before the current compile break).
- Full `cargo test --lib` with `TEMP`/`TMP = A:\wtd\test-tmp`: **1830 passed / 4 failed / 7 ignored**; the only four failures are the array tests in §5 (`A:\Temp\lib_test_ws.log`).
- Environmental `tempfile` failures under `A:\Temp` are not product bugs; with `TEMP` inside the workspace, `diagnostics::report::tests` is 3/3 and `qamar::compile::tests` is 6/6.

### 3.4 Blast radius and residual

`sha256` / `sha256_hex` feeds:

- `certification_engine`: compiler/runtime file hashes, certificate body digests, and `hmac_sha256_hex` (certificate signature when `SHAHIN_CERT_KEY` is set);
- `ownership_gate::shadow`: witness digests, TCB build digest, `compilation_id` / manifest content-address;
- `hash_file_if_exists` and every consumer of those values.

Because producer and verifier used the same non-standard function, internal sign/verify stayed self-consistent; the digest was simply not SHA-256. **Residual:** persisted certificates/manifests produced before the fix are not standard-compliant and must be regenerated before any external verifier (`sha256sum`, OpenSSL, CI) is trusted.

**Classification: Proven fixed** for the function; **Unavailable** for any pre-existing persisted artifact until regenerated.

---

## 4. Workstream B — `--arena` ownership records and verdicts

### 4.1 Two paths, two record carriers

| Concern | Default path (B) | `--arena` path (A) |
|---|---|---|
| Lowering | AST → `ast_to_mir` | AST → arena (`convert`) → `arena_to_mir` |
| Borrow fact creation | `materialize_borrow_facts_ast`; anchored by `ast_to_mir::register_borrow` via `borrow_fact_for_span` | `SemanticArena::visit_reference_expression` (`semantic_arena.rs:7020-7049`); anchored by `borrow_fact_for_node` |
| Supported borrow targets (A) | `&x`, `&s.x` | `Identifier`, and `FieldAccess` whose object is an `Identifier`; the target type must be known (`ArenaTypeKind::Unknown` suppresses the fact) |
| Move fact creation | `materialize_move_facts_ast`; type from the AST scope | `materialize_move_facts` (`semantic_arena.rs:4047`) via `maybe_record_move_fact`; gated on `type_of(source)` and `TypePropertyMap::classify` |
| Partial moves | `ast_to_mir.rs:2178-2203` emits a projected `MirMoveRecord` | `arena_to_mir.rs:1088-1105` explicitly rejects a projected transfer (Option A) |
| Copy rule | `!resolved.is_primitive()` → every non-primitive type is Move (`semantic/mod.rs:4330-4334`) | `ArenaTypeKind::Struct`: Copy iff **all fields** are Copy (spec 04_ownership.md §3.8; `semantic_arena.rs:1257-1268`) |

The gate is downstream of both. It grades the records it receives; it does not re-derive source semantics.

### 4.2 Case matrix

All runs used `target/debug/shahin.exe`, `--dump-gate-report --dump-gate-records`, and `TEMP/TMP` inside the workspace. Fixtures are under `wtd/tests/fixtures/`.

| Fixture | Default | `--arena` | Gate evidence (arena unless noted) | Missing / divergent record | Classification |
|---|---|---|---|---|---|
| `ownership_invalid_use_after_move.wtd` | exit 1, semantic `E30003` (moved value) | **exit 0**, prints `10` | `verdict=Accept`; `move_records=0`; `moves_classified=0`; `uam_checked=0` | **MoveFact missing** → ArenaToMir keeps `Copy` → no move record → no UAM check | **Proven verdict divergence**; authority **Unavailable** |
| `ownership_valid_field_move.wtd` | gate `Accept`; `move_records=1` at `Local{0,[Field(1)]}`, `fact=Some(FactId(0))`; executable `0xC0000005`, stdout `42` | **exit 1 pre-gate**: “نقل من حقل/عنصر مسقط (projection move) غير مدعوم … (العقدة 15)” | no gate report (lowering error is fatal before the gate) | Path A has **no partial-move carrier** (by design); Path B has one but its lowering is unsafe at runtime | Default **Proven runtime failure**; arena guard **Proven intentional** |
| `ownership_invalid_field_after_move.wtd` | exit 1, semantic `E30003` | exit 1, MIR validation `Local 0 used after move at b0:5`; also `StorageLive count (2) differs from StorageDead count (4)` | no gate report (validation fails first) | Arena catches it **after** lowering, not at semantic analysis; MIR well-formedness is broken | Verdict parity **Proven**; MIR defect **Proven** |
| `ownership_valid_struct_move.wtd` | exit 0, prints `101` + string; `drop_records=2`, `move_records=1` | exit 0, same output; `drop_records=4`, `move_records=1` | `OGA-DBLFREE Satisfied`; 5 destruction sites vs 3 on default | Arena emits extra drops, including the moved `Local 0` | Equivalence **Unavailable** |
| `ownership_valid_split_borrow.wtd` | exit 0, prints `1, 1` (expected `1, 2`); MIR borrow targets and `Dereference` are correct; `borrows_checked=4`, `OGA-PROV Satisfied` | exit 0, prints the same large address twice; MIR borrow targets are correct but the `Dereference` is missing; `borrows_checked=4`, `borrows_classified=2`, `oga07=0`, `OGA-PROV/NLL Satisfied` | facts exist and are anchored; gate records are consistent | Default: MIR correct, downstream codegen wrong. Arena: `ArenaToMir` lowers `*p` as `use(copy(p))`. | **Proven runtime-value defect on both**; arena cause **Proven** (missing deref); default cause **Unavailable** (downstream of MIR) |
| `ownership_invalid_same_field_borrow.wtd` | exit 0 | exit 0 | `OGA-BORROW Satisfied`; `OGA-NLL Satisfied` | none | **Correct** per `split_borrow_same_field_passes` |

### 4.3 Root cause of the `--arena` use-after-move acceptance

The missing record is **upstream of the gate**:

1. `غير_نسخ { قيمة: عدد }` has only a `عدد` field. In the arena, `ArenaTypeKind::Struct` is classified **Copy** because all fields are Copy (`semantic_arena.rs:1257-1268`, implementing spec §3.8).
2. `maybe_record_move_fact` therefore records **no** `MoveFact` for `متغير ب = أ`.
3. `ArenaToMir::consuming_transfer` sees no fact and leaves the operand as `Operand::Copy`; the arena MIR (`A:\Temp\utf8_uam_arena.out.txt`) shows `Assign(2, use(copy(0)))` for `ب = أ`.
4. The shipping MIR has `move_records=0`; the gate has no move to check, so `OGA-UAM` is vacuously `Satisfied` and the verdict is `Accept`.
5. The executable prints `10` by reading `أ.قيمة` after the assignment.

The default path rejects the same source because `semantic/mod.rs:4330-4334` moves **every non-primitive** type (`!resolved.is_primitive()`), regardless of field Copy-ness.

This is a **semantic authority conflict**, not a simple bug. The spec itself is not univocal:

- **§3.8 (structural Copy):** a struct is Copy if **all fields** are Copy. `غير_نسخ { قيمة: عدد }` therefore classifies Copy, so the arena records no MoveFact.
- **§4.1 (opt-in Copy):** “All values are moved by default when assigned or passed as arguments, **unless** the type implements `نسخ_مباشر`.” The fixture does not implement `نسخ_مباشر`, so §4.1 implies Move.
- **Path B (`!is_primitive()`):** every non-primitive type is Move; this approximates §4.1 but does not consult `نسخ_مباشر` either.
- **Fixture/test contract:** the name `غير_نسخ` (= non-Copy) and `tests/test_ownership_regression.rs::use_after_move_is_rejected` assert Move.

These cannot all be authoritative. Changing any of them merely to make the fixture pass would violate the “do not change ownership semantics to make tests pass” constraint.

**Therefore:** the verdict divergence is **Proven**; whether the arena verdict is a *false accept* or the default verdict is a *false reject* is **Unavailable** pending an owner ruling that reconciles §3.8, §4.1, and the test contract. What is not in doubt: the gate is not the cause, and `move_records=0` is the observable reason the arena cannot reject.

### 4.4 Why the arena rejects projected moves (and why that is defensible)

`arena_to_mir.rs:1071-1105` states the reason in the code:

> The Arena MIR/drop model can only represent a whole-local transfer: `MirMoveRecord` and `null_moved_place` target a whole local. A projected source (`a.b`, `a[i]`, nested) at a transfer host cannot be lowered soundly — the FieldAccess/Index lowering materializes the projected read into a fresh temp local, so any flip would record/null the temp instead of the projected origin, and a later root drop would re-destroy the moved-out sub-place (R2 double-free).

The default path’s behavior in §4.5 is consistent with that warning: it accepts the projected move and produces a crashing executable. The arena’s rejection is **conservative and intentional (Option A)**, not a missing-record false accept. The capability gap is real, but it is the safer side of the asymmetry.

### 4.5 Additional runtime findings (outside the original arena-record question, but directly evidenced)

#### (a) `ownership_valid_field_move.wtd` — default path crashes after gate Accept

Default gate evidence:

```
[GATE-REPORT] verdict=Accept
[GATE-REC] ... drop_records=1 move_records=1
[GATE-REC-DROP] place=Local { local: 3, projection: [] } ty=7 ... fact=None
[GATE-REC-MOVE] place=Local { local: 0, projection: [Field(1)] } ty=7 ... fact=Some(FactId(0))
```

Executable:

```
Executable failed with status: exit code: 0xc0000005
stdout: 42
```

The MIR dump (`A:\wtd\test-tmp\fieldmove_default.mir`) shows a well-formed record and transfer:

```text
Assign(Local 3, Use(Type 7, Move(Local 0, projection: [Field(1)])))
...
Drop(Local 3)
```

The number field prints (`42`), then the moved string is used by `اطبع_نص(الاسم)` and the process faults. The record itself is present and anchored; the fault is in the lowering/codegen of the projected `Move`/`Use`, not in record creation. The exact IR defect is **Unavailable** (no IR-level trace was captured); the symptom is **Proven**.

This finding is important for the arena decision: it demonstrates that the default path’s projected-move support is **not** a safe alternative to the arena guard today.

#### (b) `ownership_valid_split_borrow.wtd` — both paths produce wrong values

Fixture:

```text
متغير ز = زوج { أ: 1، ب: 2 }
متغير م1 = &ز.أ
متغير م2 = &ز.ب
اطبع_عدد(*م1)
اطبع_عدد(*م2)
```

Direct field access is correct (`field_probe.wtd` prints `1, 2`), so the struct literal is not the problem.

| Path | Observed program output | Expected |
|---|---|---|
| default | `1`, `1` | `1`, `2` |
| `--arena` | `186587807168`, `186587807168` (same address twice; ASCII-comma probe: `1020778249456` twice) | `1`, `2` |

Both paths gate `Accept`. The MIR dumps locate the two defects at different layers:

- **Default (`split_probe_default.mir`)**: the MIR is correct. It contains
  `Borrow(Shared, Local 0 [Field(0)]) → Local 2`,
  `Borrow(Shared, Local 0 [Field(1)]) → Local 4`,
  `Dereference(Local 2) → Local 5`,
  `Dereference(Local 4) → Local 6`.
  The executable still prints `1, 1`. The fault is **downstream of MIR** (MIR→IR/codegen); the exact line is **Unavailable**.
- **Arena (`A:\Temp\utf8_split_arena.out.txt`, MIR JSON printed by `main.rs`)**: the borrow targets are correct (`0[.f0]`, `0[.f1]`), but the dereference is absent:
  `Assign(3, borrow(Shared, 0[.f0]))`, `Assign(2, use(copy(3)))`,
  `Assign(5, borrow(Shared, 0[.f1]))`, `Assign(4, use(copy(5)))`.
  `*م1` is lowered as a **copy of the pointer** into the destination, so `print_i64` receives the address. This is a **Proven `ArenaToMir` dereference-lowering defect**.

The integration test `split_borrow_different_fields_passes` only checks lowering errors, so it does not catch either runtime defect. The gate’s `Accept` is consistent with the records; it does not check dereference codegen. **Proven runtime-value defect on both paths; arena root cause proven, default root cause unavailable.**

> **Closure update (2026-10-30) — arena half fixed (B3).** `PrefixExpression`
> with operator `*` now lowers to a real `Rvalue::Dereference` of the pointer
> place instead of returning the pointer operand unchanged. Post-fix arena MIR:
> `Assign(6, deref(2))` / `Assign(7, deref(4))`; the `print_i64` calls consume
> `copy(6)` / `copy(7)`. LLVM IR now loads through the pointer
> (`%ptr = load i64, i64* ...` → `%val = load i64, i64* %ptr`). Regression:
> `arena_to_mir::tests::split_borrow_deref_lowers_to_a_real_dereference`.
> **The default-path `1, 1` codegen fault remains open** (downstream of MIR,
> line still Unavailable); this update closes only the arena lowering defect.
> Runtime execution of the arena program could not be re-measured because this
> host denies the toolchain a writable temporary root.

#### (c) `ownership_valid_struct_move.wtd` — extra arena drops

| Path | `drop_records` | `move_records` | Runtime |
|---|---|---|---|
| default | 2 (`Local 1`, `Local 3`) | 1 (`Local 0`) | `101` + string, exit 0 |
| `--arena` | 4 (`Local 4`, `Local 2`, `Local 1`, `Local 0`) | 1 (`Local 0`) | same output, exit 0 |

The arena drops the **moved source** `Local 0` as well as the destination. No fault was observed, so this is **not** a proven double-free; it is a **record-set divergence** whose safety depends on a null-check witness that was not inspected. **Unavailable.**

#### (d) `ownership_invalid_field_after_move.wtd` — arena MIR well-formedness

The arena rejects with:

```
MIR Validation Failed: ... (1 error)
  - Local 0 used after move at b0:5
  ...
  - StorageLive count (2) differs from StorageDead count (4)
```

The first line is a correct rejection. The second is an independent MIR well-formedness defect: storage markers are unbalanced. **Proven**; it should be fixed regardless of the ownership ruling.

> **Closure update (2026-10-30) — B5 fixed.** `drop_all_active_locals` now emits
> a `StorageDead` only while the local still has an unmatched `StorageLive`
> (per-local marker counts are recomputed from the current MIR at each sweep).
> The split-borrow fixture that reported `StorageLive count (3) differs from
> StorageDead count (6)` now emits `StorageLive(0)`, `StorageLive(2)`,
> `StorageLive(4)` and `StorageDead(4)`, `StorageDead(2)`, `StorageDead(0)` —
> balanced. `Drop` emission is unchanged: a temporary that owns a value is
> still destroyed even when it never carried an explicit `StorageLive`.
> Regression: `arena_to_mir::tests::temporary_locals_keep_storage_markers_balanced`.

#### (e) Diagnostic span quality (minor)

- Default `E30003` for `ownership_invalid_use_after_move.wtd` points at `2:1` (the struct field declaration), not the use at line 8.
- The array guard’s `E20004` points at `4:1` (a blank line) because `add_error(..., None, ...)` supplies no span.

Both are **Proven** diagnostic-location defects, lower severity than the ownership gaps, but they matter for user trust and for tests that assert error locations.

---

## 5. Workstream C — four Debt-002 array test failures

### 5.1 Test inventory

All four tests are in `wtd/src/lib.rs`. Each builds a source string with **test-local** extern declarations and calls `check(source)` / `SemanticAnalyzer::analyze`.

| Test | Location | Assertion | Externs used | Historical errors |
|---|---|---|---|---|
| `test_array_set_get_operations` | `lib.rs:3804` | `lib.rs:3840` `result.is_ok()` | `مصفوفة_جديدة(سعة: عدد) -> مصفوفة`; `مصفوفة_عين(م: &مصفوفة, مؤشر: عدد, قيمة: عدد)`; `مصفوفة_احصل(م: &مصفوفة, مؤشر: عدد) -> عدد` | 6 (3× `عين`, 3× `احصل`) |
| `test_array_get_operations` | `lib.rs:3848` | `lib.rs:3872` `result.is_ok()` | `مصفوفة_جديدة`; `مصفوفة_احصل` | 1 (`احصل`) |
| `test_array_for_loop` | `lib.rs:3926` | `lib.rs:3968` `result.is_ok()` | `مصفوفة_جديدة`; `مصفوفة_عين`; `مصفوفة_احصل` | 4 (3× `عين`, 1× `احصل`) |
| `test_array_full_pipeline_multi_use` | `lib.rs:4046` | `lib.rs:4100` analyzer `errors().is_empty()`; `lib.rs:4122` MIR errors | `مصفوفة_جديدة`; `مصفوفة_عين`; `مصفوفة_احصل`; `مصفوفة_طول` | 4 (3× `عين`, 1× `احصل`); MIR assert not reached |

### 5.2 Type source: bare `مصفوفة` becomes `مصفوفة[غير معروف]`

The externs declare `-> مصفوفة` / `&مصفوفة`. The parser expands the bare name to a generic array with an unknown element. The CLI signature dump makes this explicit:

```
✓ تعريف دالة خارجية: مصفوفه_جديده (دالة(عدد) -> مصفوفة[غير معروف])
✓ تعريف دالة خارجية: مصفوفه_عين (دالة(&مصفوفة[غير معروف], عدد, عدد) -> فارغ)
✓ تعريف دالة خارجية: مصفوفه_احصل (دالة(&مصفوفة[غير معروف], عدد) -> عدد)
```

Source: `A:\Temp\array_probe_utf8.txt:67-69`.

### 5.3 The guard and why it fires

`wtd/src/semantic/mod.rs:5447-5528` intercepts `مصفوفة_احصل` / `مصفوفة_عين` calls:

- It resolves the first argument to an array (or a reference/pointer to one).
- It extracts the element type.
- `element_needs_drop` is `true` if the element `needs_drop_for_collection_access()`.
- `ShahinType::Unknown` and `TypeVar` return **`true`** (`semantic/mod.rs:657`), i.e. fail-closed.
- If unsafe, it adds `E20004` and the diagnostic is split by evidence state:
  - unknown/absent element → “نوع عنصر المجموعة غير معروف … صرّح نوع العنصر صراحة في التصريح الخارجي”;
  - proven drop-owning element → “مع عناصر تملك موارد …”.

For `مصفوفة[غير معروف]`, the element is `Unknown`, so the **unknown-element** branch is correct. The guard’s verdict is `InvalidOperation` (hard error) in both branches; only the message differs.

### 5.4 Evidence state: missing type information, not a proven violation

The four failures are **not** evidence that the arrays contain resource-owning elements. They are evidence that the program did not supply enough type information for the guard to prove safety:

- The externs are test-local and under-specified: `مصفوفة` instead of `مصفوفة[عدد]`.
- The values written/read are `عدد` (numbers), which do not need drop.
- The guard cannot see that from `مصفوفة[غير معروف]`; it therefore refuses.

**Classification: Unavailable (missing type information).** Do not relabel this as a proven resource-owning violation. Do not weaken the fail-closed policy to make the tests pass.

### 5.5 Historical vs current diagnostic — reconciliation

The historical log `A:\Temp\lib_test_ws.log` (15:17) shows the **proven-resource** message:

```
- لا يمكن استخدام 'مصفوفه_عين' مع عناصر تملك موارد: القراءة/الاستبدال الخام لا يطبق قواعد الاستعارة والإتلاف
```

That log predates the split diagnostic (source mtime 15:58). The **current** source and current `shahin.exe` (10/26 16:10) produce the **unknown-element** message for the same input. The CLI probe confirms:

```
❌ تم العثور على 2 أخطاء:
  - لا يمكن استخدام 'مصفوفه_عين': نوع عنصر المجموعة غير معروف، لذا لا يمكن إثبات أمان الوصول الخام. صرّح نوع العنصر صراحة في التصريح الخارجي
  - لا يمكن استخدام 'مصفوفه_احصل': نوع عنصر المجموعة غير معروف، لذا لا يمكن إثبات أمان الوصول الخام. صرّح نوع العنصر صراحة في التصريح الخارجي

[errorE20004] ...
   --> A:\wtd\test-tmp\array_probe.wtd:4:1
```

The old message was a **diagnostic-accuracy defect** (it claimed a proven violation that was not established). The split diagnostic fixes the message, not the verdict. The four tests still fail because they assert `is_ok()` on an under-specified source.

### 5.6 Current harness status and CLI reproduction

- **Harness:** `cargo test --lib` currently fails to compile (43 errors, §1.3). The four tests are therefore **Not Tested** in the current tree via the harness.
- **CLI:** `A:\wtd\test-tmp\array_probe.wtd` reproduces the semantic cause and the exact `E20004` diagnostic with the current binary. This is the current-tree evidence.
- **Historical:** `lib_test_ws.log` is the only full-suite evidence for the 1830/4/7 result. It is valid for the 15:17 tree, not for the current tree.

### 5.7 Treatment options (proposal only — no implementation)

| Option | Change | Pros | Cons / risk | Acceptance |
|---|---|---|---|---|
| **A. Annotate the tests** | In the four tests, declare `مصفوفة[عدد]` in the externs (test-local only). | Smallest; preserves the fail-closed policy; matches the actual element type (`عدد`). | Does not improve inference for users; test-only. | Four tests pass; a new negative test with `مصفوفة[غير معروف]` still fails closed; no product policy change. |
| **B. Infer from the constructor/usage** | Teach the analyzer to infer the element type from `مصفوفة_جديدة`/literal writes/reads when the extern is bare. | Fixes the user-facing ergonomics; tests pass unchanged. | Larger semantic change; risk of inferring a type that is not proven; must not create false accepts. | Four tests pass without edits; the negative unknown-element case still rejects; inference is documented and has its own tests. |
| **C. Keep the split diagnostic, add an error code/span** | Keep the fail-closed verdict; give the unknown-element case a distinct code and a real span (call site or extern). | Honest evidence state; better UX; no semantic change. | Does not make the four tests pass. | Message and code distinguish unknown vs proven drop-owning; span points at the call/extern; tests assert the distinction. |

Recommendation: **A + C** first (test contract + diagnostic accuracy), then evaluate **B** as a separate product decision. Do **not** change the extern types or the unknown-type rejection policy as part of the diagnosis or without owner approval.

---

## 6. Environmental constraints (reproducibility)

1. **`A:\Temp` is not writable from cargo child processes.** `tempfile` tests fail with Access Denied there. Set `TEMP` and `TMP` to `A:\wtd\test-tmp` for any test run. With that, the environmental tests pass (`diagnostics::report::tests` 3/3, `qamar::compile::tests` 6/6).
2. **PowerShell 5.1 quirks:** `&&`/`||` are rejected; `$LASTEXITCODE` expands inside double-quoted `-Command`; native stderr triggers `NativeCommandError` under `Stop`. Use script files and set `$ErrorActionPreference = "Continue"` after `setup_env.ps1`.
3. **Console encoding:** redirecting `shahin.exe` output with `>` produces UTF-16LE; Arabic appears as mojibake in the console. Convert with `Get-Content -Encoding Unicode` → `Set-Content -Encoding UTF8` before reading, or read the converted files referenced here.
4. **MIR dumps:** `--dump-before` is wired only on the default path (`main.rs:2237-2242`). The `--arena` path prints the MIR JSON of every function to stdout (`func.to_json()` in the arena section of `main.rs`), which is the arena MIR evidence used in §4.5(b).
5. **Link/run setup:** dot-source `setup_env.ps1`; the compiler writes `output.exe` in the current directory, so use a writable workspace directory (e.g. `A:\wtd\test-tmp\run\<tag>`).

---

## 7. Reproducible commands and artifacts

### 7.1 Git / preflight

```powershell
cd A:\wtd
git rev-parse --abbrev-ref HEAD          # milestone/i9.3
git rev-parse --short HEAD               # df1efa2
git diff --stat -- wtd/Cargo.toml wtd/Cargo.lock   # empty
git status --short
```

### 7.2 SHA probe

```powershell
powershell -ExecutionPolicy Bypass -File A:\Temp\build_sha_probe.ps1
# then run the produced probe / inspect:
Get-Content A:\Temp\sha_probe_run.log
```

Expected: the 10 lines in §3.2, `RUN_EXIT=0`.

### 7.3 Fixture runs (default and arena)

```powershell
powershell -ExecutionPolicy Bypass -File A:\Temp\run_case.ps1 `
  -Fixture A:\wtd\wtd\tests\fixtures\ownership_invalid_use_after_move.wtd `
  -Mode default -Tag uam_default

powershell -ExecutionPolicy Bypass -File A:\Temp\run_case.ps1 `
  -Fixture A:\wtd\wtd\tests\fixtures\ownership_invalid_use_after_move.wtd `
  -Mode arena -Tag uam_arena
```

Repeat with `-Mode default|arena` for:

- `ownership_valid_field_move.wtd`
- `ownership_invalid_field_after_move.wtd`
- `ownership_valid_struct_move.wtd`
- `ownership_valid_split_borrow.wtd`
- `ownership_invalid_same_field_borrow.wtd`

Captured outputs: `A:\Temp\case_<tag>.{out,err,code}`; UTF-8 conversions: `A:\Temp\utf8_<tag>.{out,err}.txt`.

### 7.4 Array probe

```powershell
powershell -ExecutionPolicy Bypass -File A:\Temp\run_plain.ps1 `
  -Fixture A:\wtd\test-tmp\array_probe.wtd -Tag array_probe -Extra "--stop-after mir"
```

Expected: exit 1, two `E20004` errors, “نوع عنصر المجموعة غير معروف” (see `A:\Temp\array_probe_utf8.txt`).

### 7.5 Split / field probes

```powershell
powershell -ExecutionPolicy Bypass -File A:\Temp\run_plain.ps1 `
  -Fixture A:\wtd\test-tmp\split_probe.wtd -Tag split_probe_default
powershell -ExecutionPolicy Bypass -File A:\Temp\run_plain.ps1 `
  -Fixture A:\wtd\test-tmp\split_probe.wtd -Tag split_probe_arena -Extra "--arena"
powershell -ExecutionPolicy Bypass -File A:\Temp\run_plain.ps1 `
  -Fixture A:\wtd\test-tmp\field_probe.wtd -Tag field_probe_default
powershell -ExecutionPolicy Bypass -File A:\Temp\run_case.ps1 `
  -Fixture A:\wtd\wtd\tests\fixtures\ownership_valid_split_borrow.wtd `
  -Mode arena -Tag split_arena
```

Expected: split default `1,1`; split arena the same address twice (`186587807168` for the fixture, `1020778249456` for the ASCII-comma probe); field probe `1,2`.

### 7.6 Test harness

```powershell
# current tree: compile failure (43 errors) — see A:\Temp\lib_test.log
powershell -ExecutionPolicy Bypass -File A:\Temp\run_lib_test.ps1

# historical evidence:
Get-Content A:\Temp\lib_test_ws.log | Select-String "test result:"
```

Historical: `FAILED. 1830 passed; 4 failed; 7 ignored`.

---

## 8. Next-phase recommendation and acceptance criteria

### 8.1 Gate the phase on an architectural ruling

The `--arena` use-after-move divergence cannot be fixed correctly until the owner decides which Copy rule is authoritative. The spec currently contains two rules that disagree for `غير_نسخ`:

- **Spec §3.8 (structural):** a struct is Copy iff all fields are Copy.
- **Spec §4.1 (opt-in):** all values are moved by default unless the type implements `نسخ_مباشر`; `غير_نسخ` does not.
- **Path B / fixture / test (default):** every non-primitive type is Move (a coarse §4.1 approximation).

Do **not** change any rule merely to make the fixture pass. Record the ruling as an ADR/contract update, then align both paths and the tests.

Draft ADR: `wtd/docs/compiler/decisions/ADR-OWNERSHIP-COPY-AUTHORITY-01.md` (PROPOSED — owner ruling required).

### 8.2 Work items (after approval; not started)

| ID | Work | Acceptance criteria |
|---|---|---|
| B1 | Align the arena Copy classification with the ruling; if Move is authoritative, make `غير_نسخ` move-only and record the MoveFact. | Arena and default agree on `ownership_invalid_use_after_move.wtd`; arena gate shows `move_records=1`, `uam_checked=1`; both reject with equivalent diagnostics; no new false accepts. |
| B2 | Fix or explicitly retain the projected-move guard. If retained, document it as a capability limit; if implemented, add a sound partial-move carrier. | `ownership_valid_field_move.wtd` either runs and prints `42` + the string with exit 0, or both paths reject with a clear diagnostic; no `0xC0000005`; drop schedule proven to avoid double-free/use-after-free. |
| B3 | Fix projected field borrow handling on both paths (arena lowering; default MIR→IR/codegen). | `ownership_valid_split_borrow.wtd` prints `1, 2` on default and arena; gate remains `OGA-PROV/NLL Satisfied`; add runtime-value assertions to the fixture test. |
| B4 | Prove or eliminate the arena’s extra drops. | `ownership_valid_struct_move.wtd`: arena `drop_records=2` (or a documented, null-checked reason for each extra drop); no drop of a moved local without a null-check witness; runtime stable. |
| B5 | Fix arena MIR storage-marker balance. | `ownership_invalid_field_after_move.wtd`: no `StorageLive count differs from StorageDead count`; ownership rejection still occurs. |
| C1 | Choose array treatment A+C (recommended) or A+B (see §5.7). | Four tests pass; negative `مصفوفة[غير معروف]` test still fails closed; diagnostic distinguishes unknown vs proven drop-owning; no extern-type or policy change without approval. |
| C2 | Add a real span to the array guard diagnostic. | `E20004` points at the call site or the extern declaration, not a blank line; test asserts the span. |
| H1 | Reconcile the `generate_ir_from_mir -> Result<String,String>` change with its test call sites. | `cargo test --lib` compiles; 1830+ tests pass with `TEMP` inside the workspace; the four array tests are re-runnable. |
| S1 | Regenerate pre-fix certificates/manifests; add boundary vectors. | External `sha256sum` matches the certificate digests; 55/56/63/64/65-byte and multi-block vectors are in the test suite. |

### 8.3 Stop condition

This report is the deliverable. No fix has been started. The next action is architectural review of §8.1 and approval of the §8.2 scope. Until then:

- no source/test/contract changes;
- no Git stage/commit/push/merge/rebase/reset/clean/stash;
- no conversion of **Unavailable** into **Reject** or **Satisfied**;
- no claim of a closed defect or verified security without reproducible evidence.

---

## 9. Classification summary

| Claim | Label | Basis |
|---|---|---|
| SHA-256 length encoding is fixed and standard-compliant | **Proven** | §3.2 vectors; §3.1 code |
| Pre-fix persisted artifacts are standard-compliant | **Unavailable** | Not regenerated; §3.4 |
| Arena accepts the use-after-move fixture; default rejects | **Proven** | §4.2; gate `Accept`, `move_records=0`; default `E30003` |
| Arena is a false accept (or default is a false reject) | **Unavailable** | §4.3 authority conflict; needs §8.1 ruling |
| Arena’s projected-move rejection is intentional/conservative | **Proven** | `arena_to_mir.rs:1071-1105`; §4.4 |
| Default projected-move executable crashes after gate Accept | **Proven** | §4.5(a); `0xC0000005`, stdout `42` |
| Exact cause of the projected-move crash | **Unavailable** | MIR record is well-formed; IR trace not captured |
| Split-borrow runtime values are wrong on both paths | **Proven** | §4.5(b); default `1,1`, arena address twice, expected `1,2` |
| Arena split-borrow cause: `*p` lowered as `use(copy(p))` | **Proven** | Arena MIR JSON in §4.5(b) |
| Default split-borrow cause | **Unavailable** | Default MIR is correct; fault is downstream of MIR |
| Arena field-after-move MIR storage imbalance | **Proven** | §4.5(d); 2 vs 4 |
| Arena struct-move drop-record equivalence | **Unavailable** | §4.5(c); extra drops, no fault observed |
| Same-field shared borrow is a defect | **Proven** — not a defect | §4.2; `split_borrow_same_field_passes` |
| Four array tests are missing type information, not proven violations | **Unavailable** | §5.2-5.4; `مصفوفة[غير معروف]` |
| Four array tests re-run in the current tree | **Not Tested** | §1.3 compile break; CLI probe only |
| Historical 1830/4/7 result | **Proven (historical)** | `lib_test_ws.log`, 2026-10-25 15:17 |
| Current `cargo test --lib` compilation | **Proven failure** | 43 errors, `EXITCODE=101` |

---

## 10. Artifact index

| Artifact | Purpose |
|---|---|
| `A:\Temp\lib_test_ws.log` | Historical full lib test: 1830/4/7 |
| `A:\Temp\lib_test.log` | Current compile failure: 43 errors |
| `A:\Temp\sha_probe_run.log` | SHA/HMAC vectors |
| `A:\Temp\case_<tag>.{out,err,code}` | Raw fixture runs (UTF-16) |
| `A:\Temp\utf8_<tag>.{out,err}.txt` | UTF-8 conversions |
| `A:\Temp\array_probe_utf8.txt` | Array `E20004` reproduction |
| `A:\wtd\test-tmp\fieldmove_default.mir` | Default MIR dump for the partial move |
| `A:\wtd\test-tmp\split_probe_default.mir` | Default MIR dump for the split borrow (borrow targets + deref) |
| `A:\Temp\utf8_split_arena.out.txt` | Arena MIR JSON and output for the split-borrow fixture (`186587807168` twice; deref missing) |
| `A:\Temp\utf8_uam_arena.out.txt` | Arena MIR JSON for the use-after-move fixture (`use(copy(0))`, no move) |
| `A:\wtd\test-tmp\array_probe.wtd` | Array probe source |
| `A:\wtd\test-tmp\split_probe.wtd` | ASCII-comma split-borrow probe |
| `A:\wtd\test-tmp\field_probe.wtd` | Direct field-access control |
| `A:\wtd\wtd\docs\compiler\SH-AUDIT-SHA256-LENGTH-ENCODING-FIX-01.md` | SHA fix report |

---

*End of report. Diagnosis only; no fix, no Git write, no new track.*
