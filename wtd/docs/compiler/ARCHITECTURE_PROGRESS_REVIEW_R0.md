# ARCHITECTURE PROGRESS REVIEW — R0

> Status: **READ-ONLY REVIEW — NO SOURCE/TEST/CONTRACT CHANGES.**
> Repository: STOP → READ-ONLY REVIEW AUTHORIZED 🔓 → (on completion) **STOP —
> Awaiting Lead Milestone Authorization** 🔒.
> Purpose: stop optimizing Ownership internally and identify the NEXT compiler
> subsystem that moves Shahin forward — one of M1/M2/M3, from which the Lead
> selects **one** next development batch.
> Every claim is grounded in the working tree at the cited `file:line` or the
> cited doc.

---

## 1. CURRENT SYSTEM MAP

Single arena-first pipeline (`src/main.rs`, 1,105 L). All phases are hard-gated;
the pipeline is functionally end-to-end from source to executable.

```
SOURCE (.sha)
  │   main.rs:562-585
  ▼
LEXER / PARSER (Pratt, 3,668 L) ── 879-L lexer ── exit(1) on parse errors
  │   main.rs:587-600, 632-637
  ▼
NORMALIZE → CONVERT → ARENA AST (convert.rs / ast_arena.rs)   ← e032 parity 9/9
  │   main.rs:661-687
  ▼
SEMANTIC ARENA  (7,942 L — AUTHORITY)  ── exit(1) unless --force
  │   main.rs:689-717
  ▼
OWNERSHIP PASS (advisory only, never decides)
  │   main.rs:719-756
  ▼
ARENA → MIR  (6,946 L) ── exit(1) on MIR errors
  │   main.rs:758-774
  ▼
MIR VERIFY (verifier.rs levels 1-5)
  │   main.rs:834-945
  ▼
PASS MANAGER: ownership-gate  (SOLE verdict authority, tri-state)
    → canonicalize → mir-validate → constant-fold → dce → copy-propagation
    → gvn → licm → post mir-validate
  │   main.rs:1013-1048
  ▼
MIR → LLVM IR  (mir_to_ir.rs, 3,701 L — TEXT IR)
  │   main.rs:1050-1094
  ▼
BACKEND (qamar: compile.rs + runtime.c 1,348 C lines + clang/llc subprocess)
  → output.exe → run
  │
  ▼
EXECUTABLE + STDOUT
```

Module inventory highlights (measured LOC): `parser.rs` 3,668 · `semantic_arena.rs`
7,942 · `type_inference/` 8,595 (16 files) · `arena_to_mir.rs` 6,946 ·
`mir_to_ir.rs` 3,701 · `mir_optimize.rs` 3,624 · `ownership_gate.rs` 6,191 ·
`ownership.rs` 5,075 · `lsp/` 3,301 · `diagnostics/` 1,704 · `polonius.rs` 2,346 ·
`borrow_check.rs` 2,506 · `nll.rs` 2,008 · `qamar/` 1,980 · `certification_engine.rs`
2,286. Total `src/` ≈ 136,000 LOC across 218 files (plus a vendored, non-compiled
rustc-1.94.1 reference tree ≈ 3.2 M LOC inside `src/` — debris, §5).

Library entry `lib.rs::check()` mirrors only P1→P5 (parse→semantic) and stops
**before codegen** — executable production is bin-only.

## 2. SUBSYSTEM STATUS MATRIX

| Subsystem | State | Evidence / notes |
|---|---|---|
| Lexer / Parser / Normalizer | **complete / proven** | Grammar 1.0 FROZEN (`docs/architecture/compiler_pipeline.md:138`); 86-gate E3 suite CLOSED |
| Arena AST + convert + intern | **complete / proven** | e032 differential parity 9/9; arena-first is the only shipping path |
| Semantic Arena (authority) | **proven** | E0.3.6 authority; legacy `semantic/` re-wired as silent differential oracle |
| Type inference engine (type-level) | **complete as a library** | tri_state solver, trait registry, `generics.rs:12` "type-level only — NO monomorphization in engine" |
| Monomorphization (arena_to_mir) | **partial / experimental** | E16-Core CLOSED for a provable subset only; A1 chain break; MFC-2 (ceiling) + MFC-3 (inference barrier) landed; E15/E17/E18 DEFERRED |
| MIR gen + validator + canonicalize | **complete / proven** | one-MIR identity asserted `main.rs:866-870` |
| PassManager / optimization | **complete** | constant-fold/dce/copy-prop/gvn/licm; `mir-to-ir` pass = "marker" no-op (real codegen out-of-band) |
| Ownership Gate (M6) | **closed / verified / frozen** | P0/P1-A/P1-B, OGA-NLL/DROP/DROP-I/DBLFREE, BATCH-1, BATCH-2/3 all 🔒; 88/88 gate, e2e halt battery green |
| IR generation (mir_to_ir) | **complete breadth / UNPROVEN depth** | text-LLVM-IR; **`Rvalue::Cast` emits type-as-opcode (`mir_to_ir.rs:2264-2266`) — guaranteed llc rejection; void functions default to `i64`/`ret i64 0` (`:915-938`)** |
| Backend (qamar: llc/clang/runtime.c) | **viable but env-fragile, uncertified** | bundled llc 18.1.0 (MSVC ABI) + w64devkit gcc 15.2.0 exist inside `clang+llvm...` nested path; `setup_env.ps1` canonical unblock; executable capstones never run in-tree |
| Diagnostics | **structured core complete; depth thin** | coded errors + categories + 4 renderers; only **6 explainer files** for the whole code table; exit-1-on-first-error violates "recover by default" spec |
| LSP / IDE | **engine mature, server NOT launchable** | symbols/lint/unicode well-gated (DX-2..7); `run_stdio` (`lsp_server.rs:558`) never wired; no `--lsp`; `publishDiagnostics` never transmitted; 4 advertised methods "not found" |
| Stdlib / Collections | **no named library** | only `Array` kernel kind; `قائمة`/`خريطة` names only; E10 deferred (plan exists), E1.11 not opened |
| Interop / FFI | **contract-only** | `SAFE_FFI_CONTRACT.md` written; zero `extern "C"` exports, no cdylib, no FFI tests |
| Certification / quality / tooling | **extensive, proven** | cert engine 2,286 L, audits, fuzzer, determinism, parity, xtask |
| Effect system / modules / self-host | **placeholder / not ready** | `EffectInference::infer()` always `pure()`; `modules/` 6-L shells; self-hosting explicitly NOT READY |
| Drivers / misc | functional | binary-name debris + notable micro-bug: **`main.rs:952-965` double-runs `mir-validate`** (guard `errors.iter().any(|_| true)` always true) |

## 3. PROVEN FOUNDATIONS

What a next milestone may safely build **on**:

1. **One linear arena-first authority chain** — parse → SemanticArena → ArenaToMIR →
   OwnershipGate → PassManager → IR → backend. No second authority lives in the
   production path (`main.rs:799-832` builds the gate's input from the SAME sema).
2. **Ownership Gate is complete and frozen** — tri-state verdict, single
   `pipeline_decision` halt surface, strict OGA-07, e2e exit-1/backend-continue
   enforcement proven, exit-2 pinned at the decision level. 1791/0/7 lib, 88/0 gate.
3. **Type-level inference library** (C2.1-C2.5) + trait registry/solver + the E11-E14
   closed contract suites — stable API, lossless bridge, coded diagnostics.
4. **MIR infrastructure** — validator, canonicalizer (8 transforms), CFG/Dataflow,
   one-MIR identity, PassManager with working opt passes.
5. **MFC-2 / MFC-3** already landed in the real generics path: 4096-instance ceiling
   (`arena_to_mir.rs:53`), `[E20018]` coded inference barrier (`diagnostic.rs:449`),
   turbofish fixed.
6. **Diagnostics + LSP engines** — coded errors (append-only), 12 categories, UTF-16
   correctness, lint/symbols gated DX-2..DX-7.
7. **Determinism / certification machinery** — `ir_diff`, determinism_vidator,
   fingerprinting, cert corpus, xtask governance.
8. **Toolchain present in-tree** — nested `clang+llvm-18.1.0` (llc verified: LLVM
   18.1.0, default target x86_64-pc-windows-msvc), w64devkit gcc 15.2.0, `setup_env.ps1`
   with nested-layout detection (`setup_env.ps1:49-51`), `build.rs` hard gate.

## 4. ACTIVE BLOCKERS

Blockers stop a user or a feature from working **today**. (≠ improvements.)

- **B1 — Executable production is broken/unproven at the last mile.**
  - `Rvalue::Cast` → `%N = i64 %val` (`mir_to_ir.rs:2264-2266`) — malformed IR,
    rejected by llc; any explicit int↔float/extension cast fails.
  - Void functions emitted as `define i64 … ret i64 0` (`mir_to_ir.rs:915-938`) —
    wrong ABI for the whole lower half of the language.
  - Executable capstones (`tests/e19_option_result_contract.rs:129/196/382-407`,
    gate output `30 25 -2 -4`) **have never run green in-tree**: e2e accept fixtures
    exit non-zero solely because `setup_env.ps1` (SHAHIN_LLVM_PREFIX, LIB, w64devkit)
    is not sourced. "The compiler produces runnable programs" is unproven.
- **B2 — Generic chains/recursion and trait-constrained calls don't work.**
  - The generic-call seam already computes the inner mangled name but never
    enqueues a dep edge (`arena_to_mir.rs:2593-2637`) — chains/recursion die there
    (A1); `add_dependency` is dead code (track-b F1).
  - Trait-constrained inference absent: `اضرب("أ","ب")` compiles silently, no
    `[E20001]` (MFC-4/A4); Void leaks into operator/assign validation (A5).
  - Consequence: E15 (6 failing), E16-EXT, E17, E18 all stand DEFERRED
    (`e-series-post-e16-review.md`).
- **B3 — No IDE exists.** LSP engines are gated and mature, but `run_stdio`
  (`lsp_server.rs:558`) has no entry point, `publishDiagnostics` never crosses the
  transport, and `semanticTokens/workspace/symbol/executeCommand` are advertised but
  "not found". The ROADMAP_RESET success bar ("Install → VS Code → Hello Shahin")
  is impossible today.

## 5. NON-BLOCKING GAPS

Explicitly NOT blockers (no user path is stopped); lower priority than §4:

- Stdlib/Collections kernel (E10 plan ready, needs `ArenaTypeKind` kinds + Q1-Q5) —
  a language-completeness improvement, not a corner turned.
- FFI exports (contract written, zero `extern "C"`, no cdylib) — blocked *by* B1 in
  practice (nothing to link against).
- Formatter / REPL / AST / `--ast` / `--tokens` flags — missing, but the LSP
  format/exec paths are already stubbed.
- Diagnostic explainer coverage — 6 md files vs a full code table; `--explain` is
  nearly empty.
- Incremental compilation — file-granular single-file cache only
  (`src/incremental.rs`), not query-based.
- Effect system placeholder (`infer()` = `pure()`); `modules/` 6-L shells; self-host
  explicitly NOT READY; E1.11 stdlib contract not opened.
- Housekeeping: vendored rustc-1.94.1 tree in `src/` (already gitignored-safe but
  3.2M LOC of debris); empty `lib_rest.rs`; 3 orphan bin sources; mislabeled
  `check_chars` bin mapping; **double `mir-validate` at `main.rs:952-965`**; the
  pre-existing out-of-scope `r3b_b41` legacy-pass mismatch (recorded in the
  BATCH-2/3 evidence report, §10).

## 6. DEPENDENCY GRAPH

```
frontend ──► semantic ──► MIR ──► [[ownership gate]] ──► opt ──► IR ──► backend ──► EXE
   │             │            │         (FROZEN)            │       │        │
   └◄── types / generics ──► monomorphization ──────────────┘       │        │
        (M2 lives here)                                            ▼        ▼
                                                           (M1 lives here: IR+backend)
   LSP/ide/diagnostics ──► semantic + MIR only ──────────► (M3 lives here)
```

- **M1 (backend)** depends on *everything upstream* and is the **suffix
  everything else needs for runtime proof**: M2's gate capstones are stdout-based
  (`30 25 -2 -4`), M3's demo bar is a running program, and FFI is meaningless
  without an emitter. M1 has **no downstream dependents** — it is the tail.
- **M2 (generics core)** live on the semantic→MIR→IR seam; its end-to-end proof
  rides on M1's executables. It reuses E-gate machinery + MFC-2/3.
- **M3 (DX/LSP)** depends on semantic/MIR only and could ship standalone, but its
  "Run → Hello Shahin" success bar requires M1.
- Ownership Gate is **frozen and independent** — none of M1/M2/M3 touches
  `ownership_gate.rs`, its producers (`semantic_arena.rs`, `arena_to_mir.rs` —
  note §7 boundary re-scoping), `detector_nll.rs`, or the verdict surface.

⚠️ **Boundary re-scope note (a Lead decision implied by M1):** the ownership track
froze `mir_to_ir.rs` and `qamar/` *for its own batches*. M1 is a **new track**,
so it opens those files **under M1's own contract only** — the ownership-frozen set
itself (gate + its fact producers within the ownership workflow) stays untouched.

## 7. CANDIDATE NEXT MILESTONES

Only three. Each is a complete subsystem increment, not a micro-batch.

---

### M1 — "The Executable Canyon": MIR→IR correctness + end-to-end executable certification

**Axis:** compiler completeness / MIR→IR correctness / ABI & backend integration.
**The tail of the pipeline, and today its weakest, least-proven link.**

Scope:
- IR-shape audit of `mir_to_ir.rs` (3,701 L) against the emitted corpus:
  fix `Rvalue::Cast` to legal opcodes (`fptosi`/`sitofp`/`zext`/`sext`/`trunc`);
  emit `void` functions as `void … ret void` and reconcile all call sites;
  audit store/load/register discipline and constant lowering.
- Toolchain CI-ization: source `setup_env.ps1` inside the driver/e2e path so the
  bundled llc 18.1.0 (MSVC-ABI COFF) + MinGW 15.2 link runs without manual env;
  make the BATCH-2/3 e2e Accept fixtures assert **exit 0**.
- Run the never-run executable capstones: `e19_01b`, `e19_02b`, gate capstone
  (`tests/e19_option_result_contract.rs:382-407`, expected stdout `30 25 -2 -4`),
  `c44_llvm_executable.rs`, golden `llvm/*` corpus.
- Determinism certification: byte-stable IR-text per input across runs
  (`ir_diff`/determinism machinery exists), exact-stdout equality gates.
- Fix the `main.rs:952-965` double `mir-validate` while in the validation seam.

DoD: §9.

### M2 — "The Generics Core": monomorphization chain + trait-constrained inference

**Axis:** type-system completeness.
Scope:
- A1: wire the generic-call seam (`arena_to_mir.rs:2593-2637`, inner name already
  computed) to enqueue/register dependency edges → chains + recursion; retire
  `add_dependency` dead code; close audit invariants M-1/M-3/M-7.
- MFC-4 (A4): trait-constrained inference — emit `[E20001]` obligations for silent
  `اضرب("أ","ب")`; unite trait_resolution with the constraint solver.
- A5: Void boundary; language-policy cleanup (F8).
- Re-certify E15/E16-EXT/E17/E18 **at runtime** (requires M1's executables);
  collections kernel (E10) as the natural consumer.

DoD: §9.

### M3 — "The Developer Door": launchable IDE + diagnostics depth + tooling

**Axis:** diagnostics / developer usability / interoperability (first step).
Scope:
- Wire `--lsp`/stdio into `run_stdio` (`lsp_server.rs:558`); transmit
  `publishDiagnostics`; implement OR de-advertise the 4 missing methods
  (semanticTokens, workspaceSymbols, executeCommand, pipeline-driven documentSymbols);
  fix protocol defects (responses to notifications, shutdown/exit).
- Explainers to 100% of emittable codes; `--explain`/`--list-errors` value;
  diagnostics partial-output (recover-by-default) instead of exit-1-on-first-error.
- `--ast`/`--tokens` dump modes; formatter v0 or honest de-advertising; FFI export
  readout (extern symbols reachable) as the interop seed.

DoD: §9.

---

## 8. RECOMMENDED NEXT MILESTONE

# **M1 — "The Executable Canyon": MIR→IR correctness + end-to-end executable certification.**

## 8.1 WHY NOW

1. **It is the widest lever.** Three of the axes the Lead named — *compiler
   completeness*, *MIR→IR correctness*, *ABI/backend integration* — converge on
   the same physical subsystem. M2's runtime proof (stdout capstones), M3's demo
   bar ("Run → Hello Shahin"), and FFI all hang on runnable executables produced by
   M1. Choosing M1 unblocks the two other candidates instead of ranking beside them.
2. **Breakage is concrete, today, not aspirational.** `Rvalue::Cast` emits
   type-as-opcode → **guaranteed** llc rejection; void functions are forged as
   `i64`; and the executable capstones have **never run green in-tree** (the only
   reason accept-fixture e2e exits 1 in this environment is an unsourced env).
   This is a correctness ceiling on "Shahin compiles programs", not an improvement
   wishlist.
3. **It exits the ownership-gate loop decisively.** The entire upstream half of
   the pipeline is gate-hardened and frozen; the last mile is the least-documented,
   least-certified and most environment-sensitive. It is the natural next
   architecture server because it *finally exercises the full pipeline at depth* —
   the opt passes (gvn/licm) are currently validated only as transformations, never
   as producers of a working executable.
4. **Subsystem-sized, bounded, verifiable.** An IR audit over a fixed corpus +
   canonical-shape fixes + toolchain CI-ization + output-equality certification is
   a complete, testable increment — the anti-thesis of a micro-batch. "Exact
   stdout" is a starker pass criterion than any evidence label.

## 8.2 SCOPE

**In:** `src/mir_to_ir.rs`, `src/qamar/*` (compile.rs / runtime.c link path),
`setup_env.ps1` / `.cargo` env contract, `src/main.rs` (validation seam + e2e
invocation), the executable-capstone and golden-llvm test corpus, determinism
gates. **Opened for this milestone under a new contract — explicitly NOT the
ownership-frozen set.**
**Out:** ownership_gate.rs + its fact producers + detector_nll.rs (frozen, all
tracks); new lowering features (closures→LLVM, enums beyond Option/Result, FFI
calls) — deferred to a later milestone; optimizer strategy changes; no new
authority, no contract drafting beyond this review's DoD.

## 8.3 RISKS

| Risk | Mitigation |
|---|---|
| LLVM IR text generation fiddliness (malformed shapes, register/type typos beyond the two known bugs) | the audit is corpus-driven: every golden `.sha` must emit IR accepted by the bundled `llc -O2`; llc rejection = test failure |
| Toolchain/env fragility (MSVC-ABI llc + MinGW link; nested LLVM prefix) | `setup_env.ps1` becomes part of the test contract (already canonical, `setup_env.ps1:49-51`); `build.rs` hard gate stays |
| Scope creep into backend feature work | DoD pins "canonical-shape correctness + certification only"; new lowering = separate milestone |
| Determinism noise on Windows (streams, CRLF, path separators) | existing `ir_diff`/determinism machinery + byte-stable IR assertions, not line-fuzzy |
| Collision with the ownership-frozen boundary | explicit re-scope statement in this review; gate/producers untouched; regression gate suite must stay 88/0 |

## 8.4 DEFINITION OF DONE (M1)

1. `Rvalue::Cast` lowers to legal LLVM IR (correct opcode + operand/result types);
   llc accepts every supported cast program in the corpus.
2. Void functions emit `void` with `ret void`; declaration/call/definition types
   agree everywhere; no `i64` forgery.
3. All `golden/llvm/*` IR texts are byte-stable per input across runs
   (`ir_diff` green, determinism gate green).
4. Executable capstones green and **run**: `e19_01b`, `e19_02b`, gate capstone
   stdout == exactly `30 25 -2 -4`, `c44_llvm_executable` single-source hello,
   full golden corpus produces runnable exes with exact stdout.
5. BATCH-2/3 e2e accept fixtures now assert **exit 0** (gate Accept → backend →
   runnable artifact) with no manual environment pre-setup; Reject stays exit 1.
6. `main.rs:952-965` double `mir-validate` fixed; validation runs exactly once.
7. Full regression at current thresholds unchanged: lib **1791/0/7**,
   ownership gate **88/0**, e2e halt **4/0**. Zero new warnings in touched files.
8. Evidence report + STOP — awaiting Lead authorization; no commits.

---

## 9. RECOMMENDED SEQUENCE (if the Lead approves M1)

- **M1 first** (exits the canyon and gives every later milestone runtime proof),
- then **M2** (generics core, now provable at runtime; retires E15/E17/E18),
- then **M3** (developer door + demo bar; FFI seed).

---

## STOP — Awaiting Lead Milestone Authorization 🔒

Read-only review complete. Nothing was changed: no source, no tests, no contract,
no commits. BATCH-2/3 stays CLOSED / VERIFIED / FROZEN 🔒. The single decision
held for the Lead: **select one of M1 / M2 / M3** (recommended: **M1 — The
Executable Canyon**).