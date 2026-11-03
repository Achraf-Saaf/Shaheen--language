# AO-B1A-NEXT -- Limited Ownership Observability: Design & Evidence Plan

**Date:** 2026-10-22.
**Status:** DESIGN/EVIDENCE REPORT ONLY -- no source, test, contract or
specification change was made for this item; awaiting architectural review.
**Authority:** Architectural approval (evidence-first, strictly bounded).
**Non-goals:** expanding the B1a fix, changing ownership rules, touching the
gate, claiming runtime verification.

---

## 1. Event schema and provenance

Every record produced by the limited observer uses one schema, with a mandatory
provenance class:

```text
Record {
  event_class:   Move | Drop | Dealloc        (the three approved classes)
  evidence_kind: OBSERVED | ANALYTICAL | EXPECTATION
                 // OBSERVED  = read from an actual artifact of execution or
                 //             of a real compiler run (not synthesized)
                 // ANALYTICAL= conclusion derived from observations
                 // EXPECTATION=static MIR-level prediction; NEVER presented
                 //             as an observation
  source:        which instrumentation point produced it
  subject:       local id + projection + type id
  mir_location:  (function, block, statement) when available
  context:       ordering index, build id, fixture name
  interpretation: free-text analytic note
  limits:        what this record cannot establish
}
```

Provenance rule: static expectations and runtime observations are **separate
evidence classes** and are never merged into one field. An expectation never
fills an observation slot.

### 1.1 Candidate instrumentation points (measured, read-only)

| point | what it can record | file:line (measured) | class |
|---|---|---|---|
| MIR `Instruction::Drop(place, id)` | the compiler's drop schedule (static) | `src/mir.rs` (instruction enum); dumps via `SHAHIN_DUMP_MIR_BEFORE` | EXPECTATION |
| `MirDropRecord` | the schedule's own record of a drop, 1:1 audited by the gate | `src/mir.rs`; gate audit `src/ownership_gate.rs:195-197` | EXPECTATION |
| gate counters `drop_sites_checked`, `dblfree_sites_checked`, `drop_violation`, `dblfree_violation` | static analysis verdict per fixture | `src/ownership_gate.rs:566-587` | EXPECTATION |
| codegen drop lowering -- `Instruction::Drop` => `emit_field_drops` / `emit_pointer_drop` / `emit_heap_handle_drop` | the single point where a scheduled drop becomes real code | `src/mir_to_ir.rs:2637-2663` | OBSERVED (code artifact) |
| `emit_pointer_drop` pattern | load -> bitcast -> null-check -> `call @shahin_free` -> **store null** | `src/mir_to_ir.rs:3049-3139` | OBSERVED |
| `emit_heap_handle_drop` pattern | null-check -> optional element drops -> `call @<free>` -> **store null** | `src/mir_to_ir.rs:2674-2732` | OBSERVED |
| move side effect -- `null_moved_place` after a Move | proof the mover nulls the source slot (this is the deallocation-free observable of a Move at codegen) | `src/mir_to_ir.rs:3180-3214`, call sites :3869, :4027, :4235, :4459, :4465, :6378, :6466, :6524, :6552 | OBSERVED |
| deep-copy on Copy-of-struct | `clone_owned_strings_in_place` (strdup) + `null_noncloneable_owned_fields` | `src/mir_to_ir.rs:3481-3585, 3597-3651`, used at :4267-4291 | OBSERVED |
| runtime allocator hooks | `shahin_malloc` tracks, `shahin_free` untracks | `src/qamar/runtime.c:1115-1131` | OBSERVED (potential) |
| runtime leak report | `shahin_check_leaks` at exit | `src/qamar/runtime.c:1196-1215` | OBSERVED (potential) |

### 1.2 Critical environmental fact measured during this report

`shahin_init_memory` (`src/qamar/runtime.c:1218`) is **never called** by
anything: a repo-wide search over `src/**` finds the definition and no caller,
and the generated `main` (`src/mir_to_ir.rs:1150`) does not emit a call to it.
Consequences:

* `atexit(shahin_check_leaks)` is never registered in generated programs, so
  the existing leak report **does not run today**.
* The tracking counters still work implicitly (statics zero-initialise), but
  the exit report is silently absent.

This is recorded as an **environmental blocker for the runtime half** of the
observer, not as a defect to fix in this item (fixing it = a source change, out
of the approved scope).

---

## 2. Manually classified sample (design; cases are new `.sha` scratch probes,
not repo fixtures -- no unrelated file changes)

| id | case | expected behavior | what the observer must show |
|---|---|---|---|
| S1 | valid whole-value move (`let b = a; use b;`) | one Move; source nulled at codegen; one drop of `b` | Move event (OBSERVED from codegen null of source), Drop event of `b`, no Drop of `a` |
| S2 | valid field move (`let f = s.x;` via consume) | field marked moved; whole-local drop skips or accounts for it (B1a semantics) | Move event on the field host (`Operand::Move` object), Drop accounting consistent |
| S3 | valid field read, no move (`let f = s.x;` read) | **no** move; source field survives; deep-copy at codegen | **absence** of Move event; strdup/deep-copy artifact present |
| S4 | invalid use after move | gate Reject, `OGA-UAM` violation | expectation-vs-observation agreement that rejection happened **before** any run; no runtime record exists |
| S5 | repeated drop / double-free risk (re-init then drop; drop in both branches) | exactly-once per path; `dblfree_violation = 0` | per-path drop events, each site null-checked; deallocation count <= drop count |
| S6 | case where the observer cannot establish the final runtime outcome | e.g. accepted program that still exits non-zero at the LLVM step, or a drop guarded by a runtime-null check whose taken branch is data-dependent | explicit "UNRESOLVED" record; no synthesized outcome |

Each case records: expected (EXPECTATION) / observed (OBSERVED) / conclusion
(ANALYTICAL) / uncertainty, exactly as the schema requires.

---

## 3. Observability coverage and blind spots

**Can be observed directly (with today's artifacts, no code change):**

* The full static drop schedule and its records (MIR dumps).
* The codegen shape of every drop (free-call sites, null-guards, store-null).
* The codegen shape of every move (source nulling) -- this is the closest
  executable analogue of a "Move event" that exists without new
  instrumentation.
* Gate verdicts and per-obligation counts.

**Cannot be observed without new instrumentation (blocked, needs approval):**

* **Actual executed deallocations.** The only runtime hooks are
  `track_allocation`/`untrack_allocation`, and the report path
  (`shahin_init_memory`) is dead (section 1.2). Until a caller exists, there is
  **no** runtime deallocation record at all.
* **Executed-drop vs scheduled-drop equality.** MIR drop-site counts
  (`drop_sites_checked`) count *scheduled* sites; the null-checked free means a
  scheduled drop may execute as a no-op. These two counts are **different
  populations** and must never be equated.
* **Leak-freedom.** Even with the tracker active, `total_allocated ==
  total_freed` proves only balance of tracked allocations, not absence of leaks
  (untracked allocations exist in the runtime, e.g. the tracker's own nodes are
  freed via `free` at `runtime.c:62` without untracking adjustments -- measured:
  the tracker node frees do not pass through `shahin_free`).

**Instrumentation limitations (recorded per-record in `limits`):**

* `emit_pointer_drop`/`emit_heap_handle_drop` null-checks mean a Drop event in
  code never guarantees a `shahin_free` call executed.
* Move events at runtime are invisible: nulling is a store, not a call.
* Ordering across threads does not exist in this runtime (single-threaded), so
  ordering context is process-ordered only.

---

## 4. Evidence classes: direct observations vs analytical inferences

| claim | kind | basis |
|---|---|---|
| "the schedule contains a Drop of local L at (b,s)" | OBSERVED | MIR dump artifact |
| "the gate verified L's destruction exactly-once on all reachable paths" | OBSERVED | gate report line |
| "L's drop compiles to a null-checked free" | OBSERVED | generated IR/LLVM artifact |
| "L's storage was actually freed at run k" | OBSERVED **only if** runtime hooks are active; today: UNOBSERVABLE | section 1.2 |
| "program P leaks nothing" | ANALYTICAL at best; never OBSERVED today | combination of gate + code inspection; explicitly bounded |
| "double-free impossible for P" | ANALYTICAL | per-path exactly-once analysis + null-guard; bounded by analysis soundness |
| "MIR drop count N = N frees" | **FORBIDDEN inference** | section 3 populations differ |

---

## 5. Execution prerequisites and environmental blockers

1. **Dead leak-report path (measured blocker):** `shahin_init_memory` has no
   caller; generated `main` (`src/mir_to_ir.rs:1150`) never emits it. Any
   runtime-deallocation evidence requires a one-line, separately identified,
   reversible instrumentation change (emit a call to `shahin_init_memory` in
   the generated main prologue). **Not done in this item.**
2. **Sandbox blocker (known from B1a closure section 9.2):** test binaries
   under `target\` cannot create temp dirs (OS error 5); runtime probes must run
   from a copy outside the tree (the `A:\opencode_tmp` workaround is proven).
3. **Toolchain path:** builds must use `A:\Temp\sh_build.ps1` (dummy-LLVM
   scratch path is broken, 0-byte binaries).
4. **No executable can be produced from the agent shell (measured 2026-10-23).**
   An end-to-end attempt on `tests/basics/test_minimal_kaf.sha` (B binary,
   scratch working directory) reached IR emission -- `output.exe.ll`, 5,392
   bytes, containing 2 `call void @shahin_free` and 4 `store i8* null` -- and
   then failed at the runtime-object step:

   ```
   Runtime compilation failed: Cannot create temporary file in A:\Temp\: Permission denied
   ```

   Reproduced with `TMP`/`TEMP` redirected into the scratch directory. Direct
   invocation of the toolchain isolates the cause:

   ```
   w64devkit\bin\gcc.exe -c src\qamar\runtime.c -o rt.obj
       -> exit 3, "Cannot create temporary file in ...: Permission denied"
   clang.exe -c src\qamar\runtime.c -o rt_clang.obj
       -> exit 1, "unable to open output file '...': permission denied"
   ```

   Python can create files in the same directories at the same time, so this is
   not a TMP path or a compiler-logic problem: in this shell the C toolchain
   binaries cannot create files. Consequence: no `.exe` can be linked, so the
   runtime rows (S1/S5/S6 execution) cannot be exercised from this environment
   at all. This supersedes the earlier wording "accepted rows exit non-zero at
   the LLVM step": the measured failure is at runtime-object compilation,
   before link. Running the same command from an unsandboxed shell is the first
   prerequisite of the next phase, and it must be verified before any runtime
   claim is attempted.

---

## 6. Acceptance criteria and explicit non-claims

**Acceptance criteria for the evidence phase (what a follow-up run must
satisfy to be accepted as evidence):**

1. Every record carries `evidence_kind`, and no EXPECTATION appears in an
   OBSERVED slot (spot-audit of the record log).
2. The six sample cases each have: expected, observed-or-explicitly-unobserved,
   conclusion, uncertainty -- with S6 ending UNRESOLVED rather than synthesized.
3. All counters cited are copied verbatim from artifacts with their artifact
   path; no number is hand-transcribed without a source.
4. Any source instrumentation, if later approved, is: minimal, separately
   identified, reversible, and accompanied by a before/after A/B showing no
   verdict change on the corpus.
5. No existing test is modified to make the observer pass.

**Explicit non-claims:**

* This report does **not** claim runtime verification of anything.
* MIR drop-site counts != executed drops; executed drops != deallocations;
  deallocation records != proof of absence of leaks.
* The gate's exactly-once analysis is a static property; its soundness at
  runtime is not established by this item.
* No claim is made about programs outside the sample.
* No Git operations were performed; no source, test, contract or specification
  file was changed for this item.

---

## 7. Deliverable status

Per the approval terms, this is the **design/evidence plan deliverable**.
Execution of the sample runs, and any instrumentation change (e.g. activating
`shahin_init_memory`), requires a further architectural review and approval.

**Stop here. Awaiting architectural review.**
