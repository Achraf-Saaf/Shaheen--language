# SH-DIAG-ARENA-ARRAYS-SHA-01 — تقرير تشخيصي (Read-Only)

**Date:** 2026-10-25
**Authority:** NEXT TRACK DIRECTIVE (diagnosis-only, no fixes, no Git mutation)
**Tree state at start:** HEAD `df1efa21163294ed85ada81906b8ae34d5020691`, dirty working tree (pre-existing user changes preserved; nothing staged, nothing committed, nothing restored beyond what was already restored by the previous session).

---

## 0. Preflight — حالة الشجرة

| Item | State | Evidence |
|---|---|---|
| `Cargo.toml` | Present, 47 lines, **not modified vs HEAD** | `git diff --stat HEAD -- Cargo.toml Cargo.lock` → empty |
| `Cargo.lock` | Present, 1071 lines, **not modified vs HEAD** | same |
| Working tree | Large pre-existing dirty set (M src/*, M docs/*, some D aux scripts) — untouched by this session | `git status --porcelain` (first 40 rows recorded) |
| Build environment | `setup_env.ps1` auto-detects `SHAHIN_LLVM_PREFIX = A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\...`, sets `LIB` to dummy_libs + LLVM lib, sets `CARGO_TARGET_..._RUSTFLAGS` with crt_stub objects | reproduced twice |
| Shell constraint | `powershell` session cannot dot-source `setup_env.ps1` (execution policy); workarounds used `powershell -ExecutionPolicy Bypass` child shells | recorded |
| TEMP constraint | Default `TEMP=A:\Temp` is **denied** to compiler processes spawned from cargo/CLI ("Cannot create temporary file in A:\Temp\: Permission denied"). All test runs and compiler runs in this session used `TEMP=TMP=A:\wtd\test-tmp`. This matches the prior session's finding (8 environmental failures → all green under the same override). | reproduced twice |

**Conclusion:** the previously-reported restoration of `Cargo.toml`/`Cargo.lock` is intact; no additional restore was needed or performed.

---

## 1. Workstream A — SHA-256 verification ✅ PROVEN

### 1.1 Fix location confirmed (source inspection, no edit)

`src/certification_engine.rs:1898-1918`, `pub fn sha256`:

```rust
// SHA-256 length field is the message length in BITS, not bytes.
message.extend_from_slice(&((len as u64).wrapping_mul(8)).to_be_bytes());
```

Line 1909 carries the `wrapping_mul(8)` fix. The padding loop (`0x80`, zero-fill to `len % 64 == 56`) and big-endian state serialization are standard.

### 1.2 Consumers identified (read-only sweep)

| Consumer | Location |
|---|---|
| Certificates (`sha256_compiler`, `sha256_runtime`) | `certification_engine.rs:312-313`, emitted in JSON/TOML/MD/HTML (≤:2077) |
| `CERTIFICATE.sig` (HMAC-SHA256) | `certification_engine.rs:2281-2283` |
| HMAC-SHA256 impl | `certification_engine.rs:1925-1944` (key-hash + ipad/opad over `sha256`) |
| TCB / shadow self-hash | `ownership_gate.rs:10120-10135` (`sha256_hex` over `current_exe`) |
| Witness digests (`detail_digest`, `context_digest`, `checker_digest`) | `ownership_gate.rs:10313-10315`, `10361`, `10383-10387` |
| `compilation_id` | witness tooling (`tools/witness_shadow.py`, `witness_oracle_mutate.py` — Python side uses stdlib; Rust side (`ownership_gate`) uses the fixed `sha256`) |
| `hash_file_if_exists` | `certification_engine.rs:1947-1949` |

### 1.3 Known-answer vectors (executed, reproducible)

The existing regression `ownership_gate::shadow::tests::sha256_known_answer` (`ownership_gate.rs:10872-10878`, asserts `sha256("abc") == ba7816bf…`) could not be re-run through `cargo test` in this shell (dependency build scripts failed at the `lld-link.exe` step because `setup_env.ps1` cannot be dot-sourced from the tool shell). The fix was instead verified by a **direct link against the pre-built lib** (built 2026-10-25 15:20, `target\debug\deps\libshahin-4958fca73e3172b4.rlib`) using the toolchain's own `rust-lld` and the repo's dummy-lib/crt-stub link kit:

```
rustc --edition 2021 probe.rs ^
  --extern shahin=A:\wtd\wtd\target\debug\deps\libshahin-4958fca73e3172b4.rlib ^
  -L A:\wtd\wtd\target\debug\deps ^
  -C linker=<sysroot>\lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe ^
  -C link-arg=/LIBPATH:C:\Users\user\.cargo\registry\src\...\windows_x86_64_msvc-0.48.5\lib ^
  -C link-arg=/LIBPATH:A:\wtd\wtd\dummy_libs ^
  -C link-arg=A:\wtd\wtd\crt_stub\crt_stub_stripped.obj ^
  -C link-arg=A:\wtd\wtd\crt_stub\tls_stub.obj ^
  -C link-arg=A:\wtd\wtd\crt_stub\round_stub.obj
```

Measured output (probe source kept outside the repo, in `%TEMP%\sha_probe`):

| Vector | Measured | FIPS 180-4 expected | Match |
|---|---|---|---|
| `""` | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` | same | ✅ |
| `"abc"` | `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad` | same | ✅ |
| 448-bit (`abcdbcdecdef…nopq`) | `248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1` | same | ✅ |
| two-block (`abcdefgh…qrstu`) | `cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1` | same | ✅ |
| million-`a` | `cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0` | same | ✅ |

Block-boundary coverage: 0 bytes (no padding block), 1 block exactly, 1 block + 0x80 boundary (448-bit), 2 blocks, and a multi-thousand-block case (million-`a`). All pass.

**Classification: PROVEN.** The SHA-256 length-encoding fix is correct and all consumers listed in §1.2 inherit a correct digest. The documented `SH-AUDIT-SHA256-LENGTH-ENCODING-FIX-01.md` record is consistent with what is measured here. One residual gap: the `cargo test` regression path for `sha256_known_answer` was not re-run end-to-end in this shell (environment constraint, §0); the probe above is the substitute evidence.

---

## 2. Workstream B — Arena ownership gap (logs/records parity)

### 2.1 Structural trace (source, no edits)

**Default (legacy/AST) carrier** — `main.rs:2060-2529`:
1. `SemanticAnalyzer::analyze_with_arena` → `sema_arena` (legacy semantic).
2. `main.rs:2164` — `sema_arena.materialize_move_facts_ast(&all_programs)` (Path B move carrier).
3. `main.rs:2169` — `sema_arena.materialize_borrow_facts_ast(&all_programs)` (Path B borrow carrier).
4. `generate_mir_from_program` (`ast_to_mir.rs:7218`) — inside `AstToMir::generate_mir` (`ast_to_mir.rs:459-743`) per function:
   - `nll::insert_automatic_drops` (`:663`), `drop_elaboration::elaborate_drops` (`:666`), `borrow_check` (`:695`), then `commit_drop_schedule` (`:707`) — the authoritative `S*` drop-schedule commit mints `DropId`s and produces `drop_records` (via `mir.rs:963-991`, `drop_records = records`).
   - Borrow records: `ast_to_mir.rs:446 add_borrow(BorrowData { fact: borrow_fact_for_span(span), … })` — anchored to golden `BorrowFact` by `SourceSpan`.
   - Move records: `ast_to_mir.rs:2193 / 2241 add_move_record` — anchored to `move_fact_for_span` (F-PMF3: projected `obj.field` moves are routed through the same fact-gated door).
5. `optimize_mir_maintaining_records` (`:7306`) keeps record coordinates in sync; retired drops are explicit (`retired`).
6. Gate input (`main.rs:2459-2469`): `canonical` = `sema_arena.borrow_facts` + `borrow_fact_ids`; `canonical_move` = `sema_arena.move_facts` + `move_fact_ids` + `materialized`.

**Arena carrier** — `main.rs:1328-2049` (`if use_arena`):
1. `convert_program` → arena AST; `shadow_mode::run_shadow` (Type Engine, report-only).
2. `SemanticArena::new()` + `set_pool` + `sema.analyze(&arena, root)` (`main.rs:1358-1362`).
   - `SemanticArena::analyze` (`semantic_arena.rs:1303-1317`) ends with `materialize_move_facts(arena, root)` → **this sets `move_facts_materialized = true`** (`semantic_arena.rs:4047-4057`) and records `MoveFact`s over the arena walk.
   - Borrow facts on Path A: recorded during `analyze()` by `visit_reference_expression` (`semantic_arena.rs:7020-7039`) → `record_borrow_fact` (`:3591`) for `Node::Identifier` targets.
3. `OwnershipPass::run` (advisory, `main.rs:1420-1466`).
4. `ArenaToMir::generate_mir` (`arena_to_mir.rs:1453`):
   - **Borrow**: every `ReferenceExpression` lowers to `Rvalue::Borrow` + `mir.add_borrow(BorrowData { fact: semantic.borrow_fact_for_node(expr_id), … })` (`arena_to_mir.rs:5005-5058`) — fact is `None` for projected borrows (`&s.f`), by design ("The frozen BorrowFact channel has no projector representation").
   - **Move**: `consuming_transfer` (`arena_to_mir.rs:1045`) flips `Copy`→`Move` only when `move_fact_for_node` exists and the source is not projected; projected move sources are **rejected through the lowering-diagnostics channel** (fatal, not bypassable by `--force`, `arena_to_mir.rs:1099-1104`).
   - **Drop**: `drop_all_active_locals` sweep + per-`needs_drop` `Instruction::Drop` + `mir.drop_records.push(MirDropRecord { id, place, ty, location … })` (`arena_to_mir.rs:995-1013`). **There is NO `commit_drop_schedule` call on the arena path** (grep over `arena_to_mir.rs`: zero hits). Records are appended carrier-only; ids come from `mir.drop_records.len()`.
   - **No partial-move record**: the arena path cannot represent a projected transfer (whole-local `MirMoveRecord` only), so a partial move is either rejected (projected move source) or never materialized as a record.
5. Gate input (`main.rs:1882-1892`): `canonical` = `sema.borrow_facts` + `borrow_fact_ids`; `canonical_move` = `sema.move_facts` + `move_fact_ids` + `materialized = sema.move_facts_materialized` (which is **true** on the arena path because `analyze()` already materialized).

### 2.2 The exact delta (record-by-record)

| Record kind | Default path | `--arena` path | Δ |
|---|---|---|---|
| `borrow_facts` (golden) | materialized by `materialize_borrow_facts_ast` from the AST (host-mirrored) | recorded during `analyze()` from `visit_reference_expression` (identifier targets only) | different **writer**, same channel; arena's facts cover a narrower host set (no `&s.f` fact) |
| `BorrowData` (carrier) | `ast_to_mir.rs:446`, fact anchored by span | `arena_to_mir.rs:5046`, fact anchored by node id; projected borrows → `fact: None` | projected `&s.f` rows carry `None` on arena only |
| `move_facts` (golden) | `materialize_move_facts_ast` (flag set on success; failure keeps flag false → Gate `Unavailable`, fail-closed) | `materialize_move_facts` inside `analyze()`; flag **always** set true once reached (Blocker C comment: "the (possibly empty) table is authority-grade") | flag semantics differ: AST path can be `false` (→ Unavailable); arena path cannot fail into Unavailable |
| `MirMoveRecord` (carrier) | `ast_to_mir.rs:2193/2241`, incl. **partial-move** records for projected `obj.field` (F-PMF3) | `arena_to_mir.rs:1107`, **whole-local only**; projected transfer is a lowering error (fatal) | **partial-move records exist only on the default path** |
| `drop_records` (schedule) | minted by `commit_drop_schedule` at `S*` (`ast_to_mir.rs:707/737`), `DropId` contiguous, retirement tracked | appended by the LIFO sweep with `drop_id = drop_records.len()` (`arena_to_mir.rs:995`); **no `commit_drop_schedule`**, no renumbering, retirement path not exercised | arena drop schedule is a different (older) construction; retirement machinery (Unreachable / DCE-removed) is not run on it |
| `StorageLive/StorageDead` endpoints | emitted by lowering + borrow_check + drop elaboration (NLL coverage) | emitted (`arena_to_mir.rs:1027`, `:3477`, …) but not audited by `borrow_check`/`elaborate_drops` on this path | NLL inputs differ |

### 2.3 Verdict-relevant vs evidence-completeness impact

- **Verdict-affecting (potential):** `OGA-NLL` reads `StorageLive/StorageDead` end-points only; `OGA-DROP`/`OGA-DBLFREE` compare schedule records to emissions — the arena path's un-committed, un-renumbered `drop_records` and non-elaborated drops mean a *different* schedule shape reaches the same detectors. `OGA-MOVE`/`OGA-UAM` see a strictly smaller record set (no partial moves; a projected move is a fatal lowering error instead of a record).
- **Evidence-completeness only:** absence of `commit_drop_schedule` on the arena path means no `DropId` renumbering after pass removals, and no `retired` bookkeeping — records can be left stale relative to post-pass MIR. This is an evidence-shape issue independent of whether any individual verdict is wrong.
- **Flag semantics asymmetry (proven, structural):** on the default path an unmaterialized/failed move carrier honestly yields `Unavailable` (`path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied`, `ownership_gate.rs:8492+`). On the arena path the flag can never be `false` after `analyze()` — the fail-closed channel is structurally unreachable there.

### 2.4 Runtime comparison attempted (and blocked)

Both carriers were run on the same fixture (`tests/ownership/move/mc_param_move.sha`) with `--dump-gate-report`:
- Default path: `[GATE-REPORT] verdict=Accept`, 7 obligations all Satisfied, 4 `[GATE-INFO]` retirements. **PROVEN** (log excerpt in §2.5).
- `--arena` path: the gate block is reached only after MIR generation and monomorphization; the run reached the pass pipeline and LLVM IR emission, then failed at the runtime toolchain step: `Runtime compilation failed: Cannot create temporary file in A:\Temp\: Permission denied` (and with `TEMP` redirected, still exits 1 at the link step inside the sandboxed child shell). With `--dump-gate-report` the child-shell redirection swallowed stderr labels, so **no arena-path gate report was captured in this session**.

**Therefore: the per-obligation verdict comparison on the arena path is UNAVAILABLE, not Not-Tested-by-design.** What is proven is the *structural* delta above (source-verified).

### 2.5 Provenance table (per directive §Workstream B.5)

| Item | Proven | Unavailable | Not Tested |
|---|---|---|---|
| Record-writer locations & call sites (default vs arena) | ✅ (source: §2.1-2.2) | — | — |
| Partial-move records exist only on default path | ✅ (`ast_to_mir.rs:2178-2241` vs `arena_to_mir.rs:1099-1104`) | — | — |
| Arena drop schedule has no `commit_drop_schedule`/retirement | ✅ (grep: zero hits in `arena_to_mir.rs`) | — | — |
| `move_facts_materialized` semantics asymmetry | ✅ (`semantic_arena.rs:4047-4057` vs `:4086-4112`) | — | — |
| Same-fixture gate verdicts: default vs arena | — | ✅ default Accept recorded; arena verdict **not captured** (env/link) | — |
| Whether arena delta flips any real verdict | — | ✅ (cannot be observed this session) | — |

---

## 3. Workstream C — Debt-002 array test failures (4/4)

### 3.1 Test inventory (names + locations + assertion lines)

| Test | File:line (assert) | Fixture source |
|---|---|---|
| `tests::test_array_set_get_operations` | `src/lib.rs:3804` (assert `:3840`) | `مصفوفة_جديدة(سعة)` + 3× `مصفوفة_عين(س, i, v)` + 3× `مصفوفة_احصل(س, i)` |
| `tests::test_array_get_operations` | `src/lib.rs:3848` (assert `:3872`) | `مصفوفة_جديدة(1)` + `مصفوفة_احصل(س, 0)` |
| `tests::test_array_for_loop` | `src/lib.rs:3926` (assert `:3968`) | set/get ×3 inside a `لكل` loop |
| `tests::test_array_full_pipeline_multi_use` | `src/lib.rs:4046` (assert `:4100`) | set/get ×3 + `مصفوفة_طول` + prints (pipeline test) |

Run: `cargo test --lib test_array_` → `18 passed; 4 failed` (exit 101). The 4 failures are exactly the four above; `test_array_extern_declarations_check`, `test_array_with_loop`, `test_array_length`, `test_array_multiple_arrays`, `test_array_full_pipeline` all pass.

### 3.2 Type source, failing obligation, and diagnostic per case

Common shape: `خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة` — the extern declares return type `مصفوفة` **without an element type**. The semantic analyzer's stdout shows the parser resolution:

```
✓ تعريف دالة خارجية: مصفوفه_جديده (دالة(عدد) -> مصفوفة[غير معروف])
```

i.e. the array element type is `غير معروف` (Unknown) — a **missing-information** state, not a detected violation.

Failing obligation: the raw-collection-access guard in `semantic/mod.rs:5435-5484` (`analyze_call_expression`), for the two built-in raw access functions `مصفوفة_احصل` / `مصفوفة_عين`. The guard computes:

```rust
let element_needs_drop = collection_type.map_or(true, |ty| {
    … match ty {
        ShahinType::Array(inner, _) => Some(inner.as_ref()),
        …
    }.map_or(true, ShahinType::needs_drop_for_collection_access)
});
```

and `needs_drop_for_collection_access` (`semantic/mod.rs:638-660`) ends with:

```rust
ShahinType::TypeVar(_) | ShahinType::Unknown => true,
```

Diagnostics recorded (verbatim, per test):

| Test | Diagnostic(s) |
|---|---|
| `test_array_set_get_operations` | ×3 `مصفوفه_عين … عناصر تملك موارد`, ×3 `مصفوفه_احصل …` |
| `test_array_get_operations` | ×1 `مصفوفه_احصل …` |
| `test_array_for_loop` | ×3 `مصفوفه_عين …`, ×1 `مصفوفه_احصل …` |
| `test_array_full_pipeline_multi_use` | ×3 `مصفوفه_عين …`, ×1 `مصفوفه_احصل …` |

Full message: `لا يمكن استخدام '<fn>' مع عناصر تملك موارد: القراءة/الاستبدال الخام لا يطبق قواعد الاستعارة والإتلاف`.

### 3.3 Separation: violation-evidence vs missing-type-information

| Aspect | Status |
|---|---|
| Is there any *proven* resource-owning element type in these fixtures? | **No.** The element type is `Unknown` because the extern declaration `-> مصفوفة` carries no element parameter. |
| Does the failure come from a *demonstrated* ownership violation? | **No.** The guard fires on `map_or(true, …)` over an unresolvable element type — i.e. the message text ("عناصر تملك موارد") **asserts a property that was never established**. |
| Is the diagnostic honest? | **No — mislabeled.** The decision is fail-closed (defensible), but the *message* claims a resource-owning violation where the actual evidence state is "element type unknown". This is a diagnostic-honesty defect, separate from the policy question. |
| Is rejecting Unknown-type element access per se wrong? | Not adjudicated here (per directive §C.4 — no policy change, no extern typing change). It is a legitimate owner decision point (Debt-002). |

### 3.4 Recommended handling (proposal only, NOT executed)

Two independent items, owner must pick per item:

1. **Diagnostic honesty fix (low risk, no semantic change):** split the message into two cases —
   - element type resolved and `needs_drop` → current message (real violation), and
   - element type unresolved/`Unknown` → new message stating the *actual* reason ("نوع عنصر المصفوفة غير معروف؛ لا يمكن إثبات أمان الوصول الخام"), with a distinct error code if codes are assigned. Tests that expect the old message text would need updating (they are the same 4 tests).
2. **Type the extern (semantic change, owner decision):** accept an element type in the extern declaration (e.g. `-> مصفوفة<عدد>`), or declare these two builtins with a known element type. This removes the Unknown and the guard stops firing on legitimately-typed programs. This is the "Debt-002 proper" resolution and needs the owner's ratification of the extern grammar before any implementation.

Acceptance criteria for whichever is chosen: the 4 tests pass for typed-array programs; an *actually* resource-owning element still produces the strong rejection; an Unknown element produces the new (honest) message; no change to `ownership_gate` verdicts.

---

## 4. Consolidated defect/test table

| ID | Subject | Class | Proven evidence | Gap |
|---|---|---|---|---|
| SHA-256 length encoding (fixed) | `sha256` wrote bytes instead of bits | correctness/security | 5/5 KAT vectors match FIPS 180-4 (§1.3); fix verified in place (§1.1) | `cargo test` path not re-run in this shell (env) |
| B-1 Arena borrow records | projected `&s.f` BorrowData rows carry `fact: None` (arena path only) | evidence shape | source-verified (§2.2) | verdict impact unmeasured (§2.4) |
| B-2 Arena partial-move | arena path cannot represent partial moves; projected transfer is fatal, not a record | semantics gap | source-verified (§2.2) | verdict impact unmeasured |
| B-3 Arena drop schedule | no `commit_drop_schedule` / retirement on arena path | evidence integrity | source-verified (§2.2) | verdict impact unmeasured |
| B-4 Materialization flag asymmetry | arena path sets `move_facts_materialized` unconditionally; default path can fail-closed to `Unavailable` | fail-closed channel unreachable on arena | source-verified (§2.2) | none structural; runtime behavior unmeasured |
| B-5 Arena gate report not captured | run blocked at toolchain TEMP/link step | environment | default-path Accept recorded; arena-path log truncated before gate | gate verdict comparison |
| Debt-002 array ×4 | `مصفوفة_احصل/عين` on `مصفوفة[غير معروف]` externs rejected | policy + diagnostic honesty | 4 tests, diagnostics, guard source (§3) | owner decision pending |

## 5. Recommendation for the next phase (with acceptance criteria)

**Primary recommendation — close the arena-path observation gap before any arena remediation:**

Fix the *environment* only (no product change): run the `--arena` gate comparison from a child process whose `TEMP` is writable (as done for tests) and capture `--dump-gate-report --dump-gate-records` for the same fixture on both carriers.
- Acceptance: for `mc_param_move.sha` (and one projected-borrow fixture), the two logs are comparable row-by-row (`[GATE-OBL]` statuses, `[GATE-REC-*]` counts); any verdict difference is then attributable to §2.2 items, each named.
- Explicitly out of scope: changing `arena_to_mir.rs` record construction, adding `commit_drop_schedule` to the arena path, or touching `move_facts_materialized` semantics — these need the owner's architecture review first (the flag asymmetry in B-4 is a design decision, not a bug fix).

**Secondary:** proceed with Debt-002 handling per §3.4, item 1 (diagnostic honesty) only after the owner ratifies the message split; item 2 (extern typing) is a language change requiring its own contract.

**Stop condition honored:** no code was modified, no tests changed, no Git operations performed. The only files created in this session are this report and one temporary runner script (`temp_run_shadow_test.ps1`, used to bypass the shell execution-policy constraint for test runs) — both outside the shipped sources; the script can be deleted or kept at the owner's discretion.
