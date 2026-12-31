# AO-E2E-SWEEP-01 — the execution instrument, and what it found on day one

**Status:** instrument built and green; 2 defects fixed (entry symbol, struct field layout), 2 defect families registered.
**Prepared:** 2026-11-03 · repo `A:\wtd\wtd` · HEAD at start `df1efa2` (ownership gate WIP).
**Zone:** codegen / runtime / stdlib. The ownership workstream is paused, so its files are
edited in this workstream now (`main.rs`, `ast_to_mir.rs`, `arena_to_mir.rs`,
`semantic_arena.rs`, `ownership_gate.rs`) — with no concurrent agent editing them.

---

## 1. Why this exists

The repository could prove that bad programs are *rejected*, but not that good programs
*run*. Measured before this work:

* 3 test files out of 182 integration targets called `compile_to_exe` + `run_exe`
  (`tests/e19_option_result_contract.rs`, `tests/ao_post_audit_02_slice3_shift_semantics.rs`,
  `tests/ao_post_audit_05_d1_type_propagation.rs`) — about 5 executable cells against
  ~1,700 library tests.
* Every one of those cells enters through a Latin `main`. Since `sanitize_name("main")
  == "main"`, the raw-name/sanitized-name split below was invisible by construction.
* `tests/m1_capstones/` holds 12 captured stdout goldens and `tests/golden/e2e/` holds 4
  programs, and **zero tests referenced them**.
* The only instrument that ever ran the corpus,
  `target/d1-evidence/runtime_sweep.ps1` (see `docs/compiler/AO-RUNTIME-SOUNDNESS-01.md`),
  lives in a gitignored evidence directory and swept the **legacy** path only.

## 2. The instrument

`tests/e2e_execution_sweep.rs` — self-contained test target, no `lib.rs` edit, no change
to any file the ownership workstream is editing.

It drives the **real binary** rather than a library-side replica of the pipeline, because
the ownership gate is wired in `main.rs`: a replica would drift the moment the gate
changes, and would then report green about a program the product cannot build.

Per corpus file: a dedicated cell directory (the compiler writes `output.exe`,
`output.exe.ll` and `output.exe_runtime.obj` into its CWD, so two runs in one directory
corrupt each other), `TMP`/`TEMP` pointed inside the workspace (`A:\Temp` is denied to
`gcc` and the failure looks like a compiler defect), null stdin, bounded spawn, then the
harness executes the produced `output.exe` itself and captures raw bytes instead of
scraping Arabic-labelled console text.

Classification keeps the October anchors and their order, so histograms stay comparable:
`GATE-REJECT` (`[OWNERSHIP GATE] REJECT`), `GATE-UNAVAILABLE`, `PRE-GATE` (no
`GATE-REPORT] verdict=Accept`), `HEAP-CORRUPTION` (`0xc0000374`), `CODEGEN-RUNTIME`,
`CODEGEN-LLC` (`LL IR compilation failed`), `CODEGEN-LINK`, `EXIT-NONZERO`, plus two
cells the old instrument did not have: `MISSING-EXE`, `COMPILE-TIMEOUT`, and
`ACCESS-VIOLATION` (`0xc0000005`) separated out of `EXIT-NONZERO` — an access violation
is a toolchain defect, a non-zero exit is usually the program's own decision.

Modes:

```
cargo test --test e2e_execution_sweep                      # smoke + self-check + register, ~27 s, green
SHAHIN_E2E_N=60 cargo test --test e2e_execution_sweep -- --ignored e2e_full_sweep_record
cargo test --test e2e_execution_sweep -- --ignored e2e_defect_promotion_check   # red by design
```

Population is the recorded 648-file list, copied into `tests/e2e/corpus.txt` (repo-relative,
all 648 verified present). A tree walk yields 3,537 rows because duplicate copies exist
outside the recorded corpus (`2\`), which would make the histogram meaningless.

Failing cells are **kept on disk** with their `log.txt`; passing ones are deleted.

## 3. Fixed: the arena path could not build any Arabic-named entry point

`add_main_wrapper` resolves the entry function through an eight-step ladder. Six steps
recorded the raw MIR name, two recorded `sanitize_name(...)`, and the consumer treated the
value as the IR symbol. Definition sites emit `sanitize_name(func.name)`, so for
`دالة رئيسي()` the module defined `@w_x631x626x64ax633x64a` while `@main` called
`@رئيسي()`:

```
llc.exe: error: output.exe.ll:120:22: error: expected value token
  %result = call i32 @رئيسي()
```

The same mismatch also broke the return-type lookup (it compares sanitized names), so a
`void` entry fell through to the `i32` default and became a *named* void call — a second
`llc` error waiting behind the first.

Fix: normalize once at the single consumption point (`src/mir_to_ir.rs`, ~line 987).
`sanitize_name` is idempotent (`w_`/`shahin_`/`print_`/`read_` prefixes pass through), so
the two already-sanitized paths are unaffected.

Evidence: `دالة رئيسي()` printing `أ + ب` went from `CODEGEN-LLC` to `exit 0` with program
stdout `30`. Now pinned by `tests/e2e/fixtures/print_ok.sha` in both the smoke set and the
classifier self-check.

Why it had never been seen: every existing executable test used a Latin `main`.

## 3b. Fixed: every struct field wrote index 0, and the backend now fails closed instead of guessing

**Symptom (measured).** `هيكل نقطة { س: عدد, ص: عدد }` with `نقطة { س: 10, ص: 20 }` and
`اطبع(ن.س)` printed **20** on the arena path and **10** on legacy:

```
%3 = getelementptr { i32 }, { i32 }* %1, i32 0, i32 0   ; store i64 10
%4 = getelementptr { i32 }, { i32 }* %1, i32 0, i32 0   ; store i64 20  <- same slot
```

**Root causes (three, all measured with a throwaway probe before any code changed).**

1. *Two ladders that could disagree.* `get_struct_field_offset` and `get_struct_ir_type`
   resolved the field slot and the aggregate type independently, and both ended in a
   literal default (`0 // Default to first field`, `{ i32 }`). The aggregate was right for
   `اختياري`/`نتيجة` through the BLK-1 canonical layer and wrong for user structs.
2. *Producer threw the type away.* `ArenaToMir` lowered `متغير ن = نقطة { … }` without
   re-instantiating the struct's `TypeId`, so `ن` stayed `Unknown`, `StructConstruct`
   carried `result_ty = TypeId(0)`, and the read arrived as `struct_type: ""`.
3. *Name ladders asked in one spelling only.* Registered names are stored raw (`نقطه`) and
   the ladders looked up the normalized form (`نقطة`), so every name-based rung missed.
4. *Closure captures lost their type.* `lower_closure_literal` resolved each capture's type
   **after** `reset_scopes()` had cleared the variable map, so the lookup missed and the
   capture fell back to `ShahinType::Number` — a struct local declared `Number`, and its
   field read arriving at codegen as `struct_type: "Unknown"`.

**Fix.** One layout authority in the consumer, real types in the producers:

* `src/mir_to_ir.rs`: `user_struct_layout` is now the only ladder
  (`TypeId → instantiated → arena by raw *and* normalized name → what the site declared`),
  and `resolve_aggregate_ir_type` / `resolve_field_shape` both walk it, so a GEP's value
  type and its slot cannot disagree. The `0 // Default to first field` and `{ i32 }`
  defaults are gone; `get_struct_ir_type`, `get_struct_field_type`,
  `get_struct_field_shahin_type` and `resolve_canonical_field_projection` were deleted.
* Fail closed with a named diagnostic:
  `[SH-IR-LAYOUT] cannot resolve the layout of <type> (field <f>, value TypeId <n>);
  registered fields for that name: […]` — it states what it looked for and refuses to
  address memory it cannot lay out.
* `src/arena_to_mir.rs`: a `Let`/`Const` local re-instantiates its declared type when the
  node type is unresolved (operand type is the authority), and a field read carries the
  field's own `TypeId` from the struct layout instead of a defaulted `عدد`.
* `src/ast_to_mir.rs`: capture types are read while the enclosing scope is still live, and
  `struct_name_from_operand` recovers the struct name from the lowered operand (or its
  local's declared type) before any site falls back to the literal `"Unknown"`.

**Evidence.** `cargo test --lib` → **1952 passed, 0 failed** (the two closure tests that
the fail-closed backend newly exposed are fixed at their cause, not weakened).
`cargo test --test ao_struct_layout_01` → 3/3, with `sl02` *revised to reject* the
`getelementptr { i32 }, { i32 }*` shape it had been passing on. `cargo test --test
e2e_execution_sweep` → 3/3: `generics.sha` and the new `struct_fields.sha` are promoted
into `SMOKE_CELLS` and run clean on **both** paths, printing `10` / `10, 20`.

**Still open, and deliberately not papered over.** An unresolved field type
(`ShahinType::Unknown`) still renders as `i32` in `shahin_type_to_ir`, and the legacy
`string_to_type` does not know the spec's scalar aliases (`صحيح32`, `صحيح64`, `منطق`), so
`هيكل نقطة { قيم: صحيح }` declares a field of type Unknown and is accepted silently by the
front end. Fixing the name table and rejecting unresolvable type annotations is the next
item; the layout authority now refuses to guess the *slot*, which was the silent-wrong-value
class. `capture_actual_type` keeps a `ShahinType::Number` fallback for a capture whose parent
type cannot be read at all — after this fix that only happens when the parent binding itself
has no type, and the layout authority still refuses to invent a struct slot for it.

## 4. Registered defects (`e2e_pinned_defects_still_reproduce`)

The register asserts that the *wrong* behaviour still reproduces, so the suite stays green
while defects stay visible, and a fix makes the register fail and demand promotion.
`e2e_defect_promotion_check` (ignored) asserts the correct behaviour and lists what still
fails.

**DEBT-E2E-02 — the ownership gate rejects valid Option/Result programs. Reported to its owner.**
All five `tests/m1_capstones/*.sha` capstones. They compile and run through the library
pipeline today (`e19_01b`, `e19_02b`, `e19_06`), but driven through the real binary the
arena path prints:

```
[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed reason=authority-grade UAM:
  2 emitted Move end-point(s) cross-checked; 0 use-after-move; 2 false-Move(s)
[GATE-DIAG] [OGA-UAM-FALSE-MOVE] Operand::Move(Local { local: 1, projection: [] }) at
  block 2 stmt 2 has NO matching carrier move record — emitted outside the authority carrier
```

`false_move=2` on a program with no move at all: the carriers do not cover the moves that
match-arm payload binding and argument passing emit. Legacy does not reach the gate on
these sources (`PRE-GATE`). This is the shape the instrument exists to catch — a gate-only
audit cannot see it, because the witness programs are known-good by construction and were
already proven to run.

**DEBT-E2E-03 — a program that fails to parse is accepted. Reported to the lead.**
`دالة رئيسي( {` produces two error-severity diagnostics
(`[PARSE] 2 syntax diagnostic(s) (parsing continued in recovery mode)`), and then on **both**
paths: `verdict=Accept`, `output.exe` produced, CLI exit 0.

**DEBT-E2E-04 — on the arena path the generic display keyword prints the address of a string
literal, with exit 0 and no diagnostic. Found by the IDE's live run test, not by the sweep.**

`دالة الرئيسي() { اطبع("IDE-LIVE-OK") أرجع 0 }`, driven through the real binary twice on
2026-11-03 (MSVC debug built 10:48 and GNU debug built 09:33 — same result on both):

| path | what landed between the delimiters |
|---|---|
| legacy (no `--arena`) | `IDE-LIVE-OK` |
| arena (`--arena`, the IDE default) | `1879515888832` — and a different number every run |

Both runs exit 0. Running the produced `output.exe` by hand confirms it: the same program
prints `2313502991424`, then `2407065068608` — an ASLR'd heap address, not a value the program
computed. The IR says so directly:

```
%strdup_arg_1 = call i8* @shahin_strdup(i8* %str_arg_1)
call void @print_i64(i8* %strdup_arg_1)
```

`is_generic_display_name` (AO-ARENA-GENERIC-PRINT-01) exists precisely to stop this: the arena
is meant to emit the `Constant::Int(-1)` sentinel and let the IR backend choose the printer from
the argument's resolved type. The guard at `src/arena_to_mir.rs:5439` only does that when
`semantic.type_of(arguments[0])` answers a `ShahinType` that `is_displayable_primitive` accepts;
otherwise it falls back to the frozen name table, which pins the display keyword to the numeric
printer whatever the argument is. So the observable defect is that the guard does not classify a
string-literal argument as displayable. **Why `type_of` does not answer `Str` at that call site
is not measured yet** — establishing it needs a trace inside the compiler build, which is the
next step and is deliberately not guessed here.

`اطبع_نص` is unaffected: it names its own runtime function and prints the text on both paths,
which is what the IDE's live test now uses so the test cannot be mistaken for depending on this
defect. The severity is what makes it worth the build: a user writing the generic keyword gets a
number, `exit=0`, and nothing in the log says the wrong printer was chosen.

**Follow-up measurement, same day.** The same program was run again on the three already-built
binaries — no compiler build, only the executables — after an aborted first attempt whose flag
list was malformed:

| binary | legacy | arena |
|---|---|---|
| `target/debug/shahin.exe` (MSVC, relinked 13:22:27) | `IDE-LIVE-OK` | `IDE-LIVE-OK` |
| `target/x86_64-pc-windows-gnu/debug/shahin.exe` (09:33:02) | `IDE-LIVE-OK` | `2169363659904` |
| `target/release/shahin.exe` (Oct 21, 12:51) | `IDE-LIVE-OK` | exit 1, no `output.exe`, `[DEBUG] Monomorphization loop: 0 required_instantiations` |

So the defect does not reproduce on the current debug build: the arena path prints the literal.
The 10:48 MSVC build that the IDE's live test hit no longer exists — it was replaced at 13:22 —
and the GNU build from 09:33 still shows the address, so this is a build-version difference, not
a flake and not ASLR luck.

What changed is **not attributable and not measured**. `src/arena_to_mir.rs` and `src/main.rs`
were edited again at 15:35 and 15:42, after that 13:22 link, and `src/semantic_arena.rs` has not
been touched since 07:14. The guard itself is unchanged in shape — it moved to
`src/arena_to_mir.rs:5659` and is still `semantic.type_of(arguments[0]).map_or(false, …)`, still
falling back to `crate::ast_to_mir::get_c_runtime_name` when the argument is not classified
displayable. If the current build is fixed, the change landed where `type_of` answers `Str` for a
string literal rather than in the guard. Confirming that needs a compiler build, which was not
run: the ownership team is editing those files now, and a build locks `target/` and overwrites
the binary the IDE's live tests use.

Status: **not promoted.** The IDE's live run test stays on the text-display keyword so it never
depends on which build happens to be on disk. Unrelated to this defect and recorded here
so it is not chased: the boolean case in the argument-kind matrix exits 1 on both paths because
the spelling used was a guess of mine, not because the language rejects a boolean print.

**DEBT-E2E-05 — the arena path gives a semantic error neither a code nor a position. Found while
measuring what the IDE could decorate, not from a sweep run.**
The probe program is `دالة الرئيسي() { اطبع(كلب) اطبع(كلب2) أرجع 0 }` — one undefined name used on
line 2 and line 3 — run on both paths against `target/debug/shahin.exe` (MSVC, relinked 13:22) in a
scratch CWD:

| path | what the log carries about the error | exit |
|---|---|---|
| legacy | `[errorE20001] المتغير 'كلب' غير معرّف` followed by `--> p.sha:1:1`, once per error | 1 |
| arena | `- متغير غير معرّف: كلب` under an `════` banner — no code, no position, twice | 1 |

Both exit 1, so the IDE's run path stays safe: a rejected program is never reported as a completed
one. What is missing is the only two fields a problems panel can consume — a classifier to group
and rank duplicates, and a location to draw the mark at. `src/main.rs:1114` is the arena block that
prints the bullets; `[errorE20001]` comes from the legacy branch. This is what the IDE's
`--check --json` ask is for: not prettier output, the two missing fields.

Context so the line counts are not misread: the probe ran with the stdlib absent from the scratch
CWD, so the arena log also carries several hundred `[UNSUPPORTED: new engine does not extract this
fact]` lines. That is the stdlib authority track, not a new defect, and the IDE stages the stdlib
before it runs.

**DEBT-E2E-06 — the position the legacy path prints is a constant, not a location.**
The two errors above are on line 2 (tenth character) and line 3. Both are reported as
`--> p.sha:1:1`. So the coordinate is rustc-shaped and parseable, and it is a fallback: a default
value standing where a span the compiler never recorded should be. An IDE that decorated from it
would put every error on the first character of the file and the user would read that as a claim
about their code — which is why this is registered as a defect rather than a nicety. A wrong
position is worse than an honest absence, and it is machine-readable, so it will be consumed.

**DEBT-E2E-07 — the compiler's own message templates are double-encoded in 124 of the 2,683 lines
of `src/main.rs`.**
A byte scan for the re-encoding signature (`\xc3\x98\xc2…`: UTF-8 Arabic encoded a second time)
counts 124 lines in `src/main.rs`, 1 in `src/bin/check_chars.rs`, 1 in
`src/bin/check_sha_chars.rs`, and none in any other file under `src/`. Two of them are on the path
the IDE uses by default: `src/main.rs:1114` prints the arena error banner and `src/main.rs:1396`
the `--force` hint, and both reach the compiler pane as `â\x9d\x9c Ø£Ø·Ø§Ø¡…` instead of Arabic.
The IDE detects this and says so (`looks_mojibake`, and a warning attached to a failed run whose
log is mis-encoded — `shahin_ide/src-tauri/src/lib.rs`), but it cannot repair text that arrived
already broken. `src/main.rs` was edited at 15:42 while this was measured, so the file is owned
elsewhere and nothing was changed here.

## 5. First slice record (60 corpus files × 2 paths, 139 s)

| class | arena | legacy |
|---|---|---|
| CLEAN-RUN | 21 | 22 |
| PRE-GATE | 35 | 32 |
| GATE-REJECT | 1 | 0 |
| CODEGEN-LLC | 1 | 3 |
| EXIT-NONZERO | 2 | 2 |
| ACCESS-VIOLATION | 0 | 1 |

Witnesses worth naming:

* `compiler/lexer_state.sha` [legacy] → `0xc0000005` access violation when the produced
  program runs.
* `examples/e01_hello_stdlib.sha` → `use of undefined value '@w_x62cx630x631'` on both
  paths. That symbol is `جذر`. `src/builtin_registry.rs:295` declares `جذر` as a float
  builtin and `runtime.c:1986` provides `shahin_math_sqrt`, but the only name in the
  lowering table is `رياضيات_جذر` (`src/ast_to_mir.rs:10509`). So a **declared** builtin
  with an existing runtime symbol is uncallable under its bare name — the concrete case of
  the stdlib↔ABI reconciliation gap (235 unique stdlib externs vs 78 registry entries).
  The fix site is in the ownership workstream's file, so it is a coordination item.

## 6. Files

* `tests/e2e_execution_sweep.rs` — the instrument, smoke set, classifier self-check, defect register.
* `tests/e2e/corpus.txt` — recorded 648-file population, repo-relative.
* `tests/e2e/fixtures/{print_ok,parse_error,struct_fields}.sha`, `tests/e2e/golden/*.txt` — witnesses and goldens.
  `struct_fields.sha` reads both fields of a two-field struct, so a last-write-wins layout
  cannot pass it.
* `src/mir_to_ir.rs` — the entry-symbol fix and the single layout authority, contract at the site.
* `src/arena_to_mir.rs`, `src/ast_to_mir.rs` — producers carrying the real types (DEBT-E2E-01).

Not touched: `ownership_gate.rs`, `move_tracking.rs`, `drop_elaboration.rs`, `semantic_arena.rs`, `main.rs`.

## 7. Next

1. Full 648 × 2 record (`SHAHIN_E2E_N=0`, ~35 min) to replace the October numbers.
2. ~~DEBT-E2E-01 struct field index/type in codegen~~ — fixed (see 3b). Follow-ups it
   exposed: unknown field types render `i32`, and `string_to_type` is missing the spec's
   scalar aliases; an unresolvable type annotation should be diagnosed by the front end.
3. Builtin↔runtime symbol reconciliation, with the rule: a declared builtin that has no
   runtime symbol must be diagnosed, never lowered to a mangled call that dies in `llc`.
4. `tests/golden/e2e/arrays.sha` prints `5` and exercises no array at all; `generics.sha`
   is a struct test. Both are placeholders — the golden corpus needs real content.

---

## 8. Debt status addendum — 2026-12-30 (P4/S8, M6 packaging)

Recorded at the close of P4/S8 so the register reflects the current tree, not
only the October/November measurements above:

* **DEBT-E2E-05 / DEBT-E2E-06 — still open.** The *run* path (`شغيل`) still
  prints arena errors with no code/position and legacy errors at the constant
  `1:1`. This slice did not touch `src/main.rs` diagnostics. What changed is
  that the IDE no longer depends on that path for analysis: the `shahin-lsp`
  sidecar (P4/S1–S7) publishes `publishDiagnostics` with real UTF-16 ranges
  and stable codes (`E-TYPE`, `E-OWNERSHIP`, …). Closing the run-path debts is
  the M4 slice — until then the two channels may legitimately disagree, and
  the run panel must keep naming positions it cannot verify.
* **DEBT-E2E-04 — not reproduced on the current MSVC build** (per the IDE
  live-run measurement recorded in `shahin_ide/README.md`); the GNU-build
  reproduction remains unexplained and unattributed.
* **DEBT-E2E-07 — open**, owned by the `src/main.rs` workstream; the IDE
  detects mojibake but cannot repair it.
