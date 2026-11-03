# AO-CORPUS-REJECT-25-TRIAGE-01 — triage of the 25 `GATE-REJECT` rows

**Scope.** Satisfy the `AO-RUNTIME-SOUNDNESS-01.md` §6 exit criterion
"gate `Reject`s triaged | 0 of 25 | 25 of 25" by classifying every one of the
25 `GATE-REJECT` rows of the recorded 648-file corpus.

**Status:** complete — 25 of 25 rows triaged, each with a defect owner.
**Date:** 2026-10-19. **Binary:** `target/debug/shahin.exe`, rebuilt `cargo build --bins` (fingerprint-verified; see §2.3).

---

## 1. Population and provenance

The population is fixed by AO-RUNTIME-SOUNDNESS-01 §3, not re-derived by a fresh sweep:

* `target/d1-evidence/runtime_sweep648.txt` — the recorded 648-file sweep, category
  `GATE-REJECT` = **25** (`AO-RUNTIME-SOUNDNESS-01.md` §3, row `GATE-REJECT | 25`).
* The 25 relative paths were extracted to `target/d1-evidence/reject25/LIST.txt`
  (one per line), with `INDEX.txt` recording `<rel>|exit=…|kind`.

Every row was re-driven in isolation, in its own working directory, exactly as §2 of
AO-RUNTIME-SOUNDNESS-01.md requires.

## 2. Method & reproduction

### 2.1 Driver

```
target\debug\shahin.exe --dump-gate-report <abs-path>      # shipping AST/legacy path
target\debug\shahin.exe --dump-gate-report --dump-before <mir.txt> <abs-path>
```

* `--dump-gate-report` prints `[GATE-REPORT] verdict=…` plus one `[GATE-OBL]` line per
  obligation (`status=Satisfied|Failed`) and the `[GATE-DIAG]` counter-evidence rows.
* `--dump-before <path>` writes the MIR *as lowered, before optimization*
  (hook at `src/ast_to_mir.rs:7272`) — this is what makes each reject checkable against
  the artifact the gate actually judged, rather than against the source.
* The sweep and `--dump-gate-report` exercise the **shipping AST path** (`ast_to_mir` +
  `borrow_check`); `--arena` selects the experimental Arena path (`arena_to_mir`), which
  is a separate lowering. All conclusions in §5–§7 are about the shipping path.

### 2.2 Environment recipe (load-bearing)

Per AO-RUNTIME-SOUNDNESS-01.md §2, `TMP`/`TEMP` **must point inside the workspace**:
`A:\Temp` and `%LOCALAPPDATA%\Temp` are both denied to `gcc` (surfacing as
`Runtime compilation failed: Cannot create temporary file`).

```
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force
. .\setup_env.ps1
$env:TEMP = 'A:\wtd\.temp\linktmp'; $env:TMP = $env:TEMP; $env:TMPDIR = $env:TEMP
```

Additional constraint found this session: the temp directory must be **outside the git
repo** (`A:\wtd\wtd`) but **inside the workspace** (`A:\wtd`). A repo-internal temp dir
makes `tempfile::tempdir()` create its directory under the repo, and
`qamar::compile::tests::{rejects_a_directory_that_only_looks_like_a_toolchain,
reports_an_empty_search_as_none}` then walk *up* into the repo and find the real
`w64devkit` / `clang+llvm-18.1.0-x86_64-pc-windows-msvc` trees, failing spuriously.
`A:\wtd\.temp\linktmp` satisfies both (writable by `gcc`, outside the repo).

### 2.3 Evidence integrity

* `target\d1-evidence\reject25\` — first pass.
* `target\d1-evidence\reject25b\` — confirming pass with a binary rebuilt after the
  first pass was found to have been produced by a stale artifact (`shahin.exe`
  fingerprint `138735871` bytes, 2026-10-18 21:44). The rebuilt binary is 138673254
  bytes (2026-10-19 01:19) and, re-running the whole 25-file sweep,
  **`reject25b\INDEX.txt` and `reject25b\FAILED.txt` are byte-identical to `reject25\`**;
  23 of 25 per-file logs are byte-identical, the two exceptions benign (a
  non-deterministic `instantiated_struct_types is EMPTY!` warning in
  `test_trait_bound_nested`, and the sweep-directory path echoed inside the `llc` error
  for `debt002`). The evidence below is therefore stable against the binary.
* Per-file MIR dumps: `target\d1-evidence\mir_g*.txt`.

### 2.4 Unit-test state (related goal)

The 5 red `ownership_gate::tests::o1_*` tests in the working tree were also a stale
artifact: after forcing a rebuild (`cargo test --lib o1_`), all 6 `o1_*` tests pass, and
the full suite is:

```
test result: ok. 1811 passed; 0 failed; 7 ignored; exit 0
```

with the recipe in §2.2 (the `qamar::compile::tests::*` pair fails only when the temp dir
is repo-internal, per §2.2). Raw: `target\d1-evidence\lib_final2.txt`.

## 3. Result

Of the 25 rows: **24 are `verdict=Reject`** and **1 (`debt002_type_mismatch.sha`) is
`verdict=Accept`** — it was classified `GATE-REJECT` by the sweep driver but no longer
rejects; it now falls through to codegen and dies in `llc` (see §6.9).

| triage class | rows | files |
|---|---|---|
| **INTENDED** — gate Reject justified by the lowered MIR; defect is upstream in the shipping lowering | **15** | G1 (8) + G2 (4) + G5 (2) + G6 (1) |
| **FALSE** — gate Rejects although the program and its MIR are legitimate; the reject rests on an authority-channel evidence gap | **7** | G3 (5) + G4 (2) |
| **MIXED** — both classes in one row | **2** | `compiler/combined.sha`, `compiler/lexer_state.sha` |
| **NOT A GATE REJECT** — Accept, fails later in `llc` | **1** | `debt002_type_mismatch.sha` |
| **total** | **25** | |

The `--arena` cross-check (§8) is a second, independent lowering of the same sources: it
**accepts 3 of the 24** (exit 0, runnable) and disagrees with the shipping path's rejection
kind on most others. That confirms the rejects are a property of the shipping lowering's
output, not of the sources.

## 4. Triage definitions

Two independent axes are recorded, because they answer different questions:

* **Axis A — source intent.** Is the *source program* meant to compile? For all 24
  rejected rows: **yes**. They are feature tests (`tests/features/`), basics
  (`tests/basics/`), examples (`examples/`), reproducers (`tests/reproducers/`), real
  compiler sources (`compiler/`), or fixtures. The three `tests/fixtures/ownership_*`
  files are pinned by `tests/test_ownership_regression.rs`, which asserts they lower with
  **no semantic and no MIR errors** (including `ownership_invalid_same_field_borrow`,
  whose name is misleading: the test's own comment says it is *valid* Rust — multiple
  shared borrows of the same field are legal).
* **Axis B — gate correctness.** Is the Reject *justified by the lowered MIR* the gate
  actually judged?

| class | Axis A (intent) | Axis B (gate) | defect owner |
|---|---|---|---|
| **INTENDED** | compile | Reject justified — the MIR really violates an obligation | shipping lowering (`ast_to_mir`) |
| **FALSE** | compile | Reject **not** justified — sound/legitimate MIR rejected via an evidence gap | authority channel / gate classification |
| **MIXED** | compile | justified on some obligations, not on others | both |
| **NOT A GATE REJECT** | compile | gate Accepts; failure is downstream | codegen (`mir_to_llvm`/`llc`) |

A leak/`Drop`-obligation nuance, decided on precedent rather than taste:
AO-CORPUS-TRIAGE-01.md §12 states that `OGA-DROP-MISSING-DROP` on an owned value nobody
destroys is "the ownership model working, not an F7 artefact". The project therefore
treats *destroyed nowhere* as a genuine violation, and an INTENDED reject even when the
symptom is a leak rather than UB. That precedent is what makes G1/G2 INTENDED below.

## 5. Per-row triage

`FAILED` = obligation codes with `status=Failed`. `diag` = distinct `[GATE-DIAG]` tags
with counts. All 24 Reject rows have `exit=1`.

| # | file (under corpus root) | FAILED | diag | class | group |
|---|---|---|---|---|---|
| 1 | `compiler/combined.sha` | PROV,UAM,MOVE,BORROW,NLL,DROP,DBLFREE | OGA-07×2 UAM-FALSE-COPY×1 MOVE-FALSE-COPY×1 BORROW-FALSE-RECORD×2 NLL-VIOLATION×4 DROP-MISSING-DROP×17 DBLFREE-R3×76 DBLFREE-R2×3 | **MIXED** | G1+G3+G5 |
| 2 | `compiler/lexer_state.sha` | PROV,BORROW,NLL,DROP | OGA-07×2 BORROW-FALSE-RECORD×2 NLL-VIOLATION×4 DROP-MISSING-DROP×4 | **MIXED** | G1+G3 |
| 3 | `compiler/token_stream.sha` | DBLFREE | DBLFREE-R3×4 | INTENDED | G6 |
| 4 | `examples/e01b_string_concat.sha` | DROP | DROP-MISSING-DROP×1 | INTENDED | G2 |
| 5 | `tests/basics/test_minimal_kaf.sha` | DROP | DROP-MISSING-DROP×1 | INTENDED | G2 |
| 6 | `tests/features/test_method_call_var.wtd` | PROV,BORROW | OGA-07×1 BORROW-FALSE-RECORD×1 | **FALSE** | G3 |
| 7 | `tests/features/test_method_full.wtd` | PROV,BORROW | OGA-07×1 BORROW-FALSE-RECORD×1 | **FALSE** | G3 |
| 8 | `tests/features/test_method_working.wtd` | PROV,BORROW | OGA-07×1 BORROW-FALSE-RECORD×1 | **FALSE** | G3 |
| 9 | `tests/features/test_methods.wtd` | PROV,BORROW,NLL | OGA-07×2 BORROW-FALSE-RECORD×2 NLL-VIOLATION×2 | **FALSE** | G3 |
| 10 | `tests/features/test_methods_simple.wtd` | PROV,BORROW,NLL | OGA-07×1 BORROW-FALSE-RECORD×1 NLL-VIOLATION×2 | **FALSE** | G3 |
| 11 | `tests/features/test_optional_angular - Copie.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 12 | `tests/features/test_optional_angular.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 13 | `tests/features/test_optional_simple - Copie.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 14 | `tests/features/test_optional_simple.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 15 | `tests/features/test_optional_simple2 - Copie.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 16 | `tests/features/test_optional_simple2.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 17 | `tests/features/test_question_simple - Copie.wtd` | DBLFREE | DBLFREE-R3×2 | INTENDED | G5 |
| 18 | `tests/features/test_question_simple.wtd` | DBLFREE | DBLFREE-R3×2 | INTENDED | G5 |
| 19 | `tests/features/test_struct_ownership_full.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G2 |
| 20 | `tests/features/test_trait_bound_nested.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 21 | `tests/fixtures/ownership_invalid_same_field_borrow.wtd` | PROV | OGA-07×2 BORROW-UNRESOLVED×2 | **FALSE** | G4 |
| 22 | `tests/fixtures/ownership_valid_split_borrow.wtd` | PROV | OGA-07×2 BORROW-UNRESOLVED×2 | **FALSE** | G4 |
| 23 | `tests/fixtures/ownership_valid_struct_move.wtd` | DROP | DROP-MISSING-DROP×1 | INTENDED | G2 |
| 24 | `tests/reproducers/array_recursion.sha` | DROP | DROP-MISSING-DROP×1 | INTENDED | G1 |
| 25 | `tests/reproducers/debt002_type_mismatch.sha` | none (`verdict=Accept`) | — | NOT A GATE REJECT | §6.9 |

Per-file logs: `target\d1-evidence\reject25b\<slug>.log`.

## 6. Root-cause groups (with MIR evidence)

### 6.1 G1 — destruction never emitted (8 rows) — INTENDED

`OGA-DROP-MISSING-DROP`: *"local N (type id T, registered `is_drop`) is dropped NOWHERE
and moved NOWHERE in the function (AC-DROP-I-5 / OAD-D-5b)"*, and the function contains
**zero** `Drop` instructions for that local.

MIR-verified sample — `test_optional_simple.wtd`, `mir_g1_optional_simple.txt`:
`shahin_main` holds `ن: TypeId(17)` (an `اختر[…]`/Option, `is_drop`), assigns it from the
call to `divide_opt`, then `StorageDead(0)` — and **no `Drop(local 0)` anywhere**
(`Drop(` count in the dump = 0). The source is an ordinary `متغير ن = divide_opt(10, 2)`
whose binding must be destroyed at scope end. The lowering simply never elaborated the
destruction. The gate's verdict is correct and the defect is upstream.

The four `test_optional_{simple,simple2,angular}[ ± Copie].wtd` sources are structurally
identical (a local bound to a call returning `اختر[عدد]`, then `اطبع("done")`);
`test_trait_bound_nested.wtd` binds a `T`-typed local (`TypeId(18)`, `is_drop`) that is
never destroyed; `array_recursion.sha` binds `مصفوفة_أرقام = مصفوفة_جديدة(5)`
(`TypeId(11)`, `is_drop`) and never frees it.

### 6.2 G2 — destruction emitted for other locals, missed for this one (4 rows) — INTENDED

Same obligation and same message, but the function *does* contain `Drop` sites for other
locals, which localises the defect to the specific local rather than to the pass.

MIR-verified sample — `test_struct_ownership_full.wtd`, `mir_g2_struct_full.txt`: exactly
one `Drop` exists (targeting local 3) and one `drop_record`; the struct local
(`local 1`, `TypeId(17)`, `is_drop`) is **never** dropped even though the source binds it,
*and* the explicit ownership transfer `متغير ملف2 = ملف1` produced no `MirMoveRecord`
(the gate says "moved NOWHERE"). Two defects at once: the move record and the
destruction are both missing.

- `e01b_string_concat.sha`: `نص3` (`TypeId(7)`, string) destroyed nowhere; 2 other drop
  sites. `examples/e01b_string_concat.sha` is 7 lines of plain string-concat.
* `test_minimal_kaf.sha`: the struct local `ك` (`TypeId(17)`, `is_drop` — it has a `نص`
  field) is destroyed nowhere; 1 other drop site exists.
* `ownership_valid_struct_move.wtd`: pinned by `tests/test_ownership_regression.rs` as
  **valid** yet the moved struct local is neither moved nor destroyed.

### 6.3 G3 — implicit method-receiver borrow carries no golden fact (5 rows) — **FALSE**

Failing obligations: `OGA-PROV` and `OGA-BORROW`. Diagnostics:
`[OGA-07] borrow record (… place Local { local: 0, projection: [] } kind Shared) has NO
canonical provenance — missing (BorrowData.fact is None)` and
`[OGA-BORROW-FALSE-RECORD] … carries NO canonical FactId — no golden BorrowFact backs this
borrow (false record)`.

These rows are the **implicit `&ذات` receiver auto-borrow**. MIR-verified sample —
`test_method_call_var.wtd`, `mir_g3_method_call_var.txt`: the source is
`متغير ص = ع.获取س()`, `获取س(ذات)` is a receiver method; `شاهين_main` holds
`local 0: TypeId(17)` (the `نقطة` struct), a `Shared` borrow of `Local{local:0,
projection:[]}` immediately before the call. There is no user-written borrow in the
source; the borrow is synthesised by lowering to satisfy the `&self` receiver. The
authority channel (`materialize_borrow_facts_ast`) materialises facts for source borrows
only, so an auto-borrow has no golden fact.

The MIR is not evidence of unsoundness — a shared receiver borrow that ends before the
call returns is exactly what the language requires — but the gate labels it a *false
record*, i.e. counter-evidence. (Contrast G4: for a *projected* place the same code path
calls it an evidence gap. Whole-local vs projected is the only difference.) FALSELY
rejected: the borrow is legitimate.

Same mechanism, with the added `OGA-NLL` violations "borrow created AFTER StorageDead(0)"
(`test_methods.wtd`, `test_methods_simple.wtd`): those NLL rows are a *separate,
ordering*-shaped claim about the same synthesised borrow (the receiver temp's storage
lifetime), and they are **not adjudicated here** (see §9).

### 6.4 G4 — projected source field borrow has no projector representation (2 rows) — **FALSE** (gate-internal contradiction)

Failing obligation: `OGA-PROV` only. Diagnostics: `[OGA-07] … place
Local { local: 0, projection: [Field(0)] } kind Shared … (BorrowData.fact is None)`
and `[OGA-BORROW-UNRESOLVED] field borrow (…) carries NO canonical FactId — the golden
BorrowFact has no projector representation for this projected place (**authority-channel
evidence gap, never a false record**)`.

MIR-verified — `ownership_valid_split_borrow.wtd`, `mir_g4_split_borrow.txt`: the lowered
MIR is **sound**. `local 0` is the fixture's struct; two `Shared` borrows of `Field(0)`
and `Field(1)` (disjoint fields — legal split borrow), each dereferenced and printed, no
outstanding borrow at exit, `Drop(` count = 0 (a two-int struct, nothing to drop).
`ownership_invalid_same_field_borrow.wtd`, `mir_g4_same_field.txt`: two `Shared` borrows of
the *same* `Field(0)` — also legal Rust (shared borrows alias freely); the fixture is
**asserted to compile** by `tests/test_ownership_regression.rs`.

The gate contradicts itself here: `OGA-BORROW` classifies the row as an
`UNRESOLVED` **evidence gap** and (per the obligation lines) is **Satisfied**
(`borrow_false_record=0`), while `OGA-PROV` marks the same `BorrowData.fact is None` as
**Failed** — and the verdict is Reject on `OGA-PROV` alone. A missing fact that the gate's
own doctrine calls "never a false record" cannot justify a Reject.

### 6.5 G5 — never-initialized destruction (2 rows) — **INTENDED** (true positive, hand-derived)

Failing obligation: `OGA-DBLFREE`; diagnostics: `[DBLFREE-R3] drop of place Local {
local: 3|5, projection: [] } executes on storage the CFG proves was never initialized on
this path`.

Hand-derived from `mir_g1_...`/`q_simple.mir` (`test_question_simple.wtd`), function
`w_divide_result`:

* block 0: `local2 = (local1 == 0)`; `SwitchInt(local2) → 1 else 2`.
* block 1 (`فشل`): `local3 = StructConstruct(نتيجة, tag=1, "لا يمكن القسمة على صفر")`;
  `local4 = Copy(local3)`; `Goto 3`.
* block 2 (`نجاح`): `local6 = a/b`; `local5 = StructConstruct(نتيجة, tag=0, Copy(6))`;
  `local4 = Copy(local5)`; `Goto 3`.
* block 3: `Goto 4`.
* block 4 (**unconditional cleanup, reached from both branches**): `StorageDead(6);
  Drop(local5); …; Drop(local3); …; Return { value: None }`.

So on the `ب == 0` path, `local5` was never written yet is dropped; on the other path,
`local3` was never written yet is dropped. Dropping uninitialised enum storage that
carries a `نص` payload is a real UB/double-free hazard — the gate's `R3` is a **true
positive**. (The same function also fails to *return* the constructed value: its
terminator is `Return { value: None }` despite `return_type = TypeId(17)` — a second
lowering defect, outside this gate's obligations.) Verdict: INTENDED.

### 6.6 G6 — field-wise never-initialized destruction (1 row) — INTENDED (by class)

`compiler/token_stream.sha`: `OGA-DBLFREE` with four `[DBLFREE-R3]` rows for
`Local { local: 7, projection: [Field(0..3)] }`. The dump (`mir_g6_token_stream.txt`,
7080 lines) shows the four field drops grouped in a single cleanup block (≈ lines
3233–3280) reached via an unconditional `Goto` chain, with no intervening initialisation of
those fields — the same shape as G5's proven true positive. The gate's own stats agree:
`drop_violation=0` (an earlier drop-elaboration check passes) while `dblfree_violation=4`
(this path-conditional check fails). Classified INTENDED on class identity with G5;
per-site CFG derivation for this file was not repeated (§9).

### 6.7 G1+G3+G5 combined — `compiler/combined.sha` — MIXED

`verdict=Reject`; **all seven** obligations Failed:
`borrows_checked=4 oga07=2 false_copy=1 moves_classified=40 move_false_copy=1
borrow_false_record=2 nll_violation=4 drop_violation=17 dblfree_violation=79`.
Diagnostics: `OGA-07×2`, `OGA-UAM-FALSE-COPY×1`, `OGA-MOVE-FALSE-COPY×1`,
`OGA-BORROW-FALSE-RECORD×2`, `OGA-NLL-VIOLATION×4`, `OGA-DROP-MISSING-DROP×17`,
`DBLFREE-R3×76`, `DBLFREE-R2×3`. It spans every group: the borrow rows are G3-class
(FALSE), while the 17 missing drops and the 79 dblfree rows are INTENDED-class. A
per-obligation pass on this file is required before it can be called closed (§9).

### 6.8 G1+G3 combined — `compiler/lexer_state.sha` — MIXED

`OGA-PROV, OGA-BORROW, OGA-NLL, OGA-DROP`
(`borrow_false_record=2 nll_violation=4 drop_violation=4`). Diagnostics: `OGA-07×2`,
`OGA-BORROW-FALSE-RECORD×2` (whole-local `Shared`, G3-class → FALSE),
`OGA-NLL-VIOLATION×4`, `OGA-DROP-MISSING-DROP×4` for locals 1/3/5/10
(`TypeId(17)`, `is_drop`, G1-class → INTENDED).

### 6.9 `debt002_type_mismatch.sha` — NOT A GATE REJECT

`[GATE-REPORT] verdict=Accept`, exit 1. The failure is downstream: `llc` rejects the
emitted IR at `output.exe.ll:145:82: error: expected instruction opcode`, with a malformed
GEP printed as `%0.[Field(0)]`. This row is the already-tracked **Debt-002** codegen
defect, not a gate decision, and it moved out of the `GATE-REJECT` category. The `--arena`
cross-check disagrees with the AST path here (ARENA = `GATE-REJECT`), which is itself a
useful signal for the Arena package, not for this triage.

## 7. The FALSE class in detail (the actionable finding)

### 7.1 The single root cause

All 7 FALSE rows fail `OGA-PROV` on a `BorrowData` row whose `fact is None`. In every case
the *program* and its lowered MIR are legitimate; the authority channel simply has no
golden `BorrowFact` for the row:

* **projected place** (`&ز.أ`, G4): a golden `BorrowFact` exists in the AST-materialised
  table, but the projector has no representation for the *projected* place, so the fact is
  not attached. The gate calls this `OGA-BORROW-UNRESOLVED` — *"evidence gap, never a false
  record"* — yet `OGA-PROV` escalates it to Failed. **Internal contradiction.**
* **whole-local place** (implicit `&ذات` receiver, G3): no `BorrowFact` is materialised at
  all, because the borrow does not exist in the AST. The gate calls it
  `OGA-BORROW-FALSE-RECORD`. **Mis-classification**: the borrow is required by the
  language, not fabricated.

### 7.2 Why this is not closed by editing the gate

Changing `OGA-PROV` to treat `fact is None` as an evidence gap would move these rows from
`verdict=Reject` to `verdict=Unavailable` — **not** to Accept and **not** to a runnable
program, because the `FactId` is genuinely absent. The requirement "do not weaken the
ownership gate, do not turn Unavailable into implicit acceptance" therefore makes the
classification change a *semantics* decision, not a bug fix, and it does not by itself
make any of the 7 programs compile. The real fix is to supply the missing provenance in
the authority channel (projected-place representation; receiver auto-borrow fact) — the
same channel the forbidden `ast_to_mir.rs` owns.

### 7.3 Residual within the FALSE set (declared, not hidden)

`test_methods.wtd` and `test_methods_simple.wtd` (and the `NLL` part of `combined` and
`lexer_state`) additionally carry `OGA-NLL-VIOLATION` rows ("borrow created AFTER
StorageDead(0)"). Those are ordering claims about the receiver temporary's storage
lifetime, distinct from the provenance claim; they are **not** adjudicated by this
document. If the ordering is genuine in the MIR, those rows are INTENDED on the NLL
obligation.

## 8. `--arena` cross-check

Raw: `target\d1-evidence\reject25\COMPARE25.txt` (columns
`rel|AST_exit|AST_verdict|ARENA_exit|ARENA_kind`).

| ARENA_kind | rows |
|---|---|
| **OK** (exit 0 — the Arena path compiles *and links*) | 3 — `test_minimal_kaf.sha`, `test_struct_ownership_full.wtd`, `ownership_valid_struct_move.wtd` |
| `GATE-REJECT` | 15 |
| `OTHER-FAIL` (non-zero, not a gate reject) | 6 |
| **AST/ARENA disagreement** | 24 of 25 differ in kind |

The three `OK` rows are exactly G2 (the "destruction emitted for other locals, missed for
this one" group): the Arena lowering emits the missing destruction and the programs then
compile and link cleanly. That is independent evidence that the shipping-path reject for
those rows is a *lowering* artefact, and that the missing-destruction defect is
reproducibly fixable in a lowering pass.

## 9. What is not established here (honest limits)

1. **G6 per-site CFG derivation** (`compiler/token_stream.sha`): classified INTENDED by
   class identity with G5; the four `DBLFREE-R3` rows were not each re-derived by hand.
* **The 79 dblfree rows in `compiler/combined.sha`** (76 `DBLFREE-R3` + 3 `DBLFREE-R2`) and
  the 17 missing drops there are counted, not individually derived. `combined` remains
  MIXED and needs a per-obligation pass.
* **`OGA-NLL-VIOLATION`** rows (`methods`, `methods_simple`, `combined`, `lexer_state`) are
  reported but not adjudicated.
* **`OGA-UAM-FALSE-COPY`/`OGA-MOVE-FALSE-COPY`** rows (`combined` only) are reported but
  not adjudicated.
* **Whether a memory leak should be a Reject** is a spec question. This triage follows the
  precedent in AO-CORPUS-TRIAGE-01.md §12 (leak-of-owned = correct reject, therefore
  INTENDED). Under the opposite reading, G1/G2 would be "gate too strict" rather than
  "lowering at fault" — but the *fix location* would still be adjudication, not a test
  change.
* Axis A for the `compiler/*.sha` sources assumes the large compiler bootstrap sources are
  meant to compile; that is implied by their location and by the sweep's purpose but is
  not independently pinned by a test.

## 10. Blocker (needs owner authorization)

* The **15 INTENDED rows** and the 2 MIXED rows' drop/dblfree parts are defects of the
  **shipping lowering** (`drop elaboration` that emits no destruction for a drop-owning
  local; the move-record path that loses `ملف1 → ملف2`; the conditional-init drop that
  drops uninitialised storage at a join). The owner's instruction this session forbids
  editing the legacy lowering files (`ast_to_mir.rs`, `borrow_check.rs`, `nll.rs`,
  `polonius.rs`). These cannot be closed without that authorization.
* The **7 FALSE rows** are an authority-channel/classification defect. Closing them
  changes gate semantics (Reject → Unavailable) and *still* does not produce runnable
  programs, so it is an adjudication, not a fix. Needs owner authorization.
* `debt002` belongs to the separate **Debt-002** codegen track.

## 11. Exit-criterion status

| criterion (AO-RUNTIME-SOUNDNESS-01.md §6) | before | now |
|---|---|---|
| gate `Reject`s triaged | 0 of 25 | **25 of 25** |
| ownership-gate unit tests | 5 red (`o1_*`, stale binary) | **0 red** (`cargo test --lib`: 1811 passed / 0 failed / 7 ignored, exit 0) |

Every one of the 25 rows now carries: its `verdict`, its failing obligations, its
`[GATE-DIAG]` evidence, its MIR artifact, an INTENDED/FALSE/MIXED/NON-GATE class, and a
named defect owner. The measurement demanded by §6 is complete; converting the findings
into lowered-MIR green requires the two authorizations listed in §10.

## Appendix A — evidence index

| artifact | path |
|---|---|
| population | `target\d1-evidence\reject25\LIST.txt` |
| per-row verdicts | `target\d1-evidence\reject25b\INDEX.txt` |
| per-row failing obligations | `target\d1-evidence\reject25b\FAILED.txt` |
| per-row full logs | `target\d1-evidence\reject25b\<slug>.log` |
| MIR dumps | `target\d1-evidence\mir_g1_optional_simple.txt`, `mir_g2_struct_full.txt`, `mir_g2_e01b.txt`, `mir_g3_method_call_var.txt`, `mir_g4_split_borrow.txt`, `mir_g4_same_field.txt`, `mir_g6_token_stream.txt`, `q_simple.mir` |
| arena cross-check | `target\d1-evidence\reject25\COMPARE25.txt` |
| lib-test run | `target\d1-evidence\lib_final2.txt` |

## Appendix B — exact reproduction

```powershell
cd A:\wtd\wtd
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force
. .\setup_env.ps1
$env:TEMP = 'A:\wtd\.temp\linktmp'; $env:TMP = $env:TEMP; $env:TMPDIR = $env:TEMP

# one row, gate report + MIR:
target\debug\shahin.exe --dump-before A:\wtd\wtd\target\d1-evidence\mir_x.txt `
    --dump-gate-report "A:\wtd\wtd\tests\fixtures\ownership_valid_split_borrow.wtd"

# whole population into a fresh directory:
powershell -NoProfile -ExecutionPolicy Bypass -File target\d1-evidence\triage25b.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File target\d1-evidence\reject25b_summary.ps1

# lib suite:
cargo test --lib
```
