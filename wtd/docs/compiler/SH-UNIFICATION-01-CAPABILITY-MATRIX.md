# SH-UNIFICATION-01 — Unified-Core Capability Matrix
## Measured evidence for the ratification decision (2026-11-04)

> **Current status (2026-11-05, stage 3 closed).** Latest measurement is §14.10:
> G2 **136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 splits** (byte-identical to the
> stage-2 baseline) and G3 **146 rows, 145 MATCH / 1 MISMATCH**. The single
> mismatch is `compiler/combined.sha`, whose direction has flipped: the Arena
> route now builds and runs the self-host program (`تم بنجاح!`), and the legacy
> route is the failing side (`AO-LEGACY-BOOL-MIXED-WIDTH-01`, pinned, not
> repaired). §§1–14.9 are the historical record of how the earlier numbers were
> obtained; §14.15 is the revised closure review of stage 3. **Arena is still not
> ratified** — stages 4–7 remain.
>
> **Stage 4 (frontend unification) is contract-first and not implemented.**
> The final design/evidence deliverable is
> [`SH-UNIFICATION-01-PHASE4-CONTRACT-R2.md`](SH-UNIFICATION-01-PHASE4-CONTRACT-R2.md)
> (R1 is superseded): six routes mapped with file:line evidence, an 11-program
> measured route matrix, the sources-of-truth table, the target
> `ParseService`/`CheckPipeline` contract, migration plan M0–M7, and seven decisions.
> **D-1 is approved** — an unclosed `}` at EOF becomes `E10003` in M1 (witness:
> fixture 02, today accepted on both routes; see R2 appendix E). D-2…D-6 remain
> open, D-7 (extra `}`) is open and out of scope. No `src/` or `tests/` file was
> modified for it.

This document replaces prose claims about the Arena core with numbers. It answers
the two questions the contract gate (G2/G3) actually asks:

1. Does the Arena core reach the same **accept/reject verdict** as the pipeline
   shipping today, on real programs?
2. Does the Arena core produce the same **program behavior** (MIR → IR → runtime
   output) for the programs both accept?

Everything below was measured on this workstation with the built compiler, on the
working tree that already carried the ownership track's edits. Nothing here is
inferred from module structure or from a count of `match` arms.

---

## 1. Instrument and corpus

Corpus: the 146 self-hosting/production programs the compiler is meant to build
itself with — `compiler/*.sha` (14), `src/stdlib/*.sha` (32),
`tests/ast_100/test_0*.sha` (100).

Verdict instrument: `shahin --compare <file>` per program, which runs both
pipelines and prints a `Semantic differ:` line only when they disagree. The line
carries `old valid=… (N errors)` and `new valid=… (M errors)`, which is enough to
classify each program into three states:

| Class | Meaning |
|---|---|
| `AGREE` | Same verdict and the same reported error count. |
| `SAME_VERDICT_DIFF_SET` | Same accept/reject, different error count — the engines do not agree about *what* is wrong. |
| `VERDICT_SPLIT` | One engine accepts the program and the other rejects it. Forbidden state under SH-UNIFICATION-01. |

Reproduce (the sweep and the per-target runner live in `.temp/uni_parity/`; the
permanent instruments are the two test targets in §5):

```
target/debug/shahin.exe --compare <file.sha>        # per program
/usr/bin/bash .temp/uni_parity/sweep_compare.sh     # whole corpus -> verdict3.tsv
/usr/bin/bash .temp/uni_parity/run_targets.sh uni01 <test targets…>
```

**Harness caveat that must not be read as capability.** `certification::run_arena_pipeline`
returns without analyzing anything when the parser produced errors, so a file that
fails to parse shows `arena = 0 errors`. Several early `xtask parity-report` rows
showed `arena=0` for that reason. The corpus sweep above uses `--compare`, which
runs the real pipelines; the `0`s were recorded as an instrument artifact, not as
an Arena result.

---

## 2. Verdict parity — before and after this session

| Measurement point | AGREE | SAME_VERDICT_DIFF_SET | VERDICT_SPLIT |
|---|---|---|---|
| Baseline at session start | 134 | 10 | **2** |
| After AO-ARENA-IMPORT-NOTFOUND-01 | 136 | 10 | **0** |
| After the `اختر` repairs (§4) | 136 | 10 | **0** |

146/146 programs now reach the same verdict on both routes. The two splits were
`compiler/ast.sha` and `compiler/diagnostic.sha`, and both had one cause: they
import `compiler/span`, which does not exist, and only the legacy analyzer
reported it. The Arena core ignored `ImportStatement` entirely, called those
programs valid, and lowered them to MIR.

The residual 10 files are all rejected by both engines with different error
counts — a diagnostic-coverage gap, not a capability gap. They are the self-hosted
compiler sources, which is exactly where the remaining surface lives:

| File | Legacy errors | Arena errors |
|---|---|---|
| `lexer.sha` | 247 | 113 |
| `ast_validator.sha` | 46 | 15 |
| `ast_printer.sha` | 35 | 7 |
| `combined_self_host.sha` | 31 | 27 |
| `متجهات.sha` | 19 | 6 |
| `مفاتيح.sha` | 15 | 7 |
| `مزامنة.sha` | 14 | 10 |
| `self_host.sha` | 11 | 2 |
| `قوائم.sha` | 9 | 5 |
| `عمليات.sha` | 7 | 6 |

---

## 3. Why verdict parity is not enough

Verdict parity says the two engines make the same *decision*. It says nothing
about the *code they emit for an accepted program*. The `اختر` family below was
invisible to `--compare` for exactly that reason: both engines returned
`valid=true`, both produced an executable, both exited 0 — and they printed
different things.

### AO-ARENA-SWITCH-SILENT-DROP-01 — closed

`ArenaToMir`'s conditional-branch loop had no `SwitchValue` arm; the normalizer
rewrites `اختر` into a conditional expression whose branches carry the compared
value (`normalizer.rs::switch_to_conditional`), so every `حالة` hit the `_ => {}`
catch-all and was deleted during lowering. Only `افتراضي` survived.

Witness, four-arm switch called with 1, 2, 3, 9:

| Route | Before | After |
|---|---|---|
| default CLI | `أول ثاني تالت افتراضي` | unchanged |
| `--arena` | `افتراضي افتراضي افتراضي افتراضي` | `أول ثاني تالت افتراضي` |

Fix: `src/arena_to_mir.rs` now lowers a `SwitchValue` arm as an equality test on
the discriminant followed by `Terminator::SwitchInt`, chains the failure edge into
the next arm, opens a scope for arm locals and drops them on both edges, and
handles `ConditionalBranchKind::Default` explicitly.

### AO-ARENA-SWITCH-RETURN-EXHAUST-01 — closed

`SemanticArena::statement_guarantees_value` only knew `Node::SwitchStatement`,
which the normalizer never emits for a real program, and it did not look through
`ExpressionStatement`. A function returning from inside switch arms was therefore
rejected by the Arena core — `الدالة 'ف' تعلن نوع الإرجاع Str لكن جسمها لا يرجّع
قيمة في كل المسارات` — on a source the legacy route accepted. Measured directly:

```
rt_sw.sha   legacy -> (empty output)      arena -> NO_EXE (analysis reject)
```

Fix: the check now unwraps expression statements and treats a normalized
conditional as exhaustive only when **every** arm guarantees a value **and** a
default arm exists. A `اختر` without `افتراضي` whose arms return stays rejected;
that case is a test cell (`shuni01_08`), so the repair cannot quietly become an
over-acceptance.

### AO-SWITCH-TAIL-STATEMENT-01 — closed (front-end, affected both routes)

`parse_switch_statement` advanced past its own closing brace while every other
block-bodied statement leaves the brace for the enclosing loop, which advances
again. The net effect was that the **first token of the statement following a
switch was skipped**, on both routes, with no parse error:

```
top-level statements: 2
    fn "ف" body stmts=2
        [0] switch "اختر"
        [1] expr ")"          <- was `اطبع("بعد")`; the call was deleted
```

and, when the switch ended a function body, the following top-level function was
absorbed into that body, so the program node carried one function instead of two
and `رئيسية` never ran. That is why the legacy route printed an empty line for
`اطبع(ف(1))` above.

Fix: `src/parser.rs` no longer consumes the switch's closing brace; the loop that
owns the statement owns the brace. After the fix the same probe parses as
`[0] switch, [1] print` and the runtime output of both routes is identical,
including the tail statement:

```
sw_print.sha  legacy -> أول|بعد|ثاني|بعد|تالت|بعد|افتراضي|بعد|
              arena  -> أول|بعد|ثاني|بعد|تالت|بعد|افتراضي|بعد|
rt_sw.sha     legacy -> أول|      arena -> أول|
```

### AO-ARENA-IFLET-SILENT-DROP-01 — open

`ConditionalBranchKind::IfLet` still falls through the catch-all in
`ArenaToMir` and is discarded. It is deliberately **not** armed in this slice:
turning it into a hard error changes which programs are accepted, and that needs
its own suite evidence rather than being smuggled into a codegen fix. It is also
not silently ignored any more — the catch-all now emits a diagnostic
(`AO-ARENA-LOWER-SILENT-DROP-01`) for unlowerable statements.

---

## 4. Static surface, with the expressibility correction

Counting `match` arms is not a capability matrix, and counting enum variants is
not either — a kind that no parser can produce is unimplemented language surface,
not an Arena gap.

| Measure | Value | Reading |
|---|---|---|
| `arena::Node` variants (`src/ast_arena.rs`) | 65 | arena IR surface |
| `impl Expression for` in `src/ast.rs` | 38 | legacy expression surface |
| `impl Statement for` in `src/ast.rs` | 24 | legacy statement surface |
| `pub enum Pattern` variants | 11 | 7 of them are reachable |
| Patterns the parser can emit | 7 | `Wildcard`, `IntLiteral`, `StrLiteral`, `BoolLiteral`, `Binding`, `EnumUnit`, `EnumTuple` |
| Patterns **no source can express** | 4 | `Struct`, `Array`, `Range`, `Or` — unimplemented surface, not Arena gaps |
| `fn visit_*` in `SemanticArena` | 54 | 12 `Node` kinds have no visitor and reach `visit_default` |

The 12 unvisited kinds are benign for scoping purposes — `visit_default` walks
children — but one of them is why the import split existed: `ImportStatement` had
no visitor, so the Arena core performed **no cross-file import authority at all**.

---

## 5. Permanent instruments added

| Target | Cells | Pins |
|---|---|---|
| `tests/sh_uni01_import_parity.rs` | 4 | unresolvable import is a hard error in the Arena core, existing module is accepted, both CLI routes reject the same source, the arena route stops before lowering |
| `tests/sh_uni01_switch_parity.rs` | 6 | parser keeps the statement after `اختر`; both functions stay top-level; arena accepts exhaustive switch returns; arena still rejects a switch with no default; both routes print the matching arm **and** the tail statement; a switch's return value reaches the caller on both routes |

One shared import resolver was introduced, `src/import_paths.rs`, and the legacy
analyzer's private copy was deleted so no second path authority can be revived.

---

## 6. Ratification status

**The Arena core is not ratified as the unified semantic core.**

What is now solid, by measurement:

* Verdict parity holds across the whole 146-program corpus — 0 splits, and the two
  that existed are closed with one shared authority, not with a special case.
* Import-path resolution has exactly one implementation, used by both routes, and
  it fails closed.
* `اختر` means the same thing on both routes at analysis, MIR, and runtime — the
  one construct where agreement was previously proven false.
* The parser no longer deletes source silently.
* 99 regression cells across 14 targets in the changed zones are green (§7).

What is not done:

1. **Cross-file import authority on the analysis side.** The Arena core now detects
   an unresolvable import; it still does not import the *symbols* a file declares
   publicly. `AO-IMPORT-AUTHORITY-SCOPE-01` remains implemented only in the legacy
   analyzer. Until that moves, the Arena core cannot compile the corpus's real
   programs, only reject them identically.
2. **Diagnostic-set parity.** 10 corpus programs are rejected by both engines with
   different error counts, and the two engines still speak different languages
   (legacy English, Arena Arabic) with no shared stable code + span model.
3. **Codegen parity beyond `اختر`.** The switch family was found because it was the
   cheapest place to look after verdict parity passed. The corpus has no automated
   *output* comparison between the routes; without one, agreement at `valid=true`
   is not evidence about emitted code.
4. **`IfLet` in `ArenaToMir`** (AO-ARENA-IFLET-SILENT-DROP-01) is un-armed.
5. **IDE/LSP single authority** is unmeasured (tasks #71–#74); the LSP still runs
   the Arena `OwnershipPass` on its own rather than the full MIR ownership route.
6. **`Node::SwitchStatement` is dead surface for real programs** — it exists in the
   arena and in `statement_guarantees_value`, but the normalizer rewrites every
   switch away before conversion. The legacy node shape and the arena node shape
   are not the same language surface, and that must be settled before anyone
   treats one engine's node coverage as the specification.

Gate consequence: G2 (verdict parity) is **met with evidence**; G3 (behavior/
codegen parity) is **not met** — it is now known to be unmeasured rather than
assumed good. G4 (single authority for imports across the boundary) is **partly
met**: resolution is unified, symbol import is not.

---

## 7. Regression evidence for the repairs in this slice

The corpus sweep was re-run after the parser and MIR changes and produced the
same classification as before it (`136 / 10 / 0`, same ten files, same error
counts), so the repairs did not move any program across the accept/reject line.

Per-target run on this tree, one cargo job at a time
(`.temp/uni_parity/run_targets.sh uni01 …`):

| Target | Result |
|---|---|
| `sh_uni01_switch_parity` | 6 passed, 0 failed |
| `sh_uni01_import_parity` | 4 passed, 0 failed |
| `e033_mir_validator_pipeline` | 9 passed, 0 failed |
| `audit_independent` | 1 passed, 0 failed |
| `extern_import_boundary` | 5 passed, 0 failed |
| `stdlib_unsupported_boundary` | 7 passed, 0 failed |
| `legacy_pattern_arm_bindings` | 8 passed, 0 failed |
| `arena_nll_partial_drop_coverage` | 3 passed, 0 failed (run with the repo-root `output.exe*` scratch cleared) |
| `certification` | 5 passed, 0 failed |
| `e2e_execution_sweep` | 6 passed, 0 failed, 2 ignored |
| `ao_post_audit_01_pipe_parser` | 8 passed, 0 failed |
| `lang_validation` | 3 passed, 0 failed |
| `dx5_definition_probes` | 17 passed, 0 failed |
| `e15_generic_function_semantics` | 17 passed, 0 failed |

That is 99 cells across 14 targets in the changed zones (parser, Arena analysis,
Arena MIR, imports, ownership-adjacent e2e, LSP definition probes, generics), all
green. This is a targeted set, not the full suite: the ~180-target sweep holds
`target/debug/shahin.exe` for a long time and blocks the ownership track's builds,
so it is not run without agreement. Files touched by this slice: `src/parser.rs`
(unmodified by any other track before this change), `src/arena_to_mir.rs`,
`src/semantic_arena.rs`, `src/import_paths.rs`, `src/semantic/mod.rs`, `src/lib.rs`,
plus the two new test targets.


## 9. AO-BRANCH-JOIN-01 — branch-join control flow in the ownership pass

Opened as its own bounded track (tests first, `tests/sh_uni01_branch_join.rs`)
because the shared compiler files were under concurrent edit. `src/ownership_pass.rs`
itself was clean in `git status` at the time of the change, so the repair landed
in one file with no overlap.

**Measured surface first.** The legacy AST has no if *statement*: `اذا` parses as
`IfExpression` and `normalize_program` rewrites it (and `طابق`, and `اختر`) into
`ConditionalExpression`. A shape probe over an `اذا / غير_اذا / والا` program
returns exactly one live branch node kind, `Conditional` (`shuni01_20`). So the
sequential arms `visit_if_statement` / `visit_if_expression` are dead surface for
real programs, not the live defect, and `Node::IfStatement` has no allocation
site in `src/convert.rs` at all.

**What was actually missing.** The R7 join in `visit_conditional_expression`
already restored the pre-branch state per arm and unioned moves. It had no
notion of divergence: an arm that moves a value and then `رجع` leaves the
function, yet its end state still entered the join, so the code after the branch
saw the value as moved. That is a false reject on the only path that reaches it.
The pass also had no single join rule — each branch form did its own thing.

**Repair.** One divergence-aware join used by every branch form:

- `body_diverges` — proven-diverging bodies are `رجع`, a block containing one, an
  `UnsafeBlock` around one, an `اذا` where both arms diverge, and a conditional
  where every arm *and* the default diverge. Everything else is treated as
  falling through, so an unproven arm still contributes its moves. Non-terminating
  loops are deliberately not modelled: proving them would only add precision.
- `visit_branch_arm` — restore the entry state, analyze the arm, keep its end
  state only if the arm can fall through.
- `join_fallthrough_states` — fold the reachable end states; when none is
  reachable, restore the entry state and leave the (unreachable) tail alone.
- Applied to `visit_conditional_expression`, `visit_if_statement`,
  `visit_if_expression` and `visit_match_expression`, so the same rule decides
  every branch form rather than one rule per construct.

**Contract cells (9, all green).** The gate did not loosen: a move inside an
`اذا` without `والا`, a move in one arm of an exhaustive branch, a move in a
non-diverging `حالة`, and a move in one arm whose other arm re-initializes the
variable are all still rejected (`shuni01_21…24`), while the arms-analyzed-from-
the-entry-state, the terminating `اذا`, the terminating `حالة`, and the
all-arms-diverge cases are accepted (`shuni01_25…28`). Two end-to-end cells run
the real CLI routes: the terminating-branch program compiles on both and prints
identically (`اخذ` / `نص`, exit 0) — before the repair the Arena route refused to
compile it at all — and the use-after-move program is still refused by both with
no executable (`shuni01_29`, `shuni01_30`).

**Audit point 1 of the ownership review, adjudicated.** `visit_return_statement`
returning `WalkControl::Continue` is inert: `ArenaVisitor::visit_node` is pure
dispatch (`src/arena_visitor.rs:43`) and never inspects the returned control, so
each override must visit its own children and no node is visited twice. There is
no double-move there. The real gap in that review was the join, now closed.

**Decision-source divergence, measured without overstating it.** On the four
unsafe branch shapes the legacy *analyzer* reports no error (it restores the
entry state when there is no else, `src/semantic/mod.rs:7897`), so
`run_old_pipeline` says `semantic_valid = true` where the Arena core says false.
That does not mean the legacy route ships an unsafe program: the MIR-level
`ownership_gate` catches it downstream and the default CLI refuses with
`[OGA-UAM-USE] use-after-move`. It does mean two different components decide
ownership on that route, which is exactly the multiple-decision-sources problem
the unified core exists to remove. No program was observed reaching an executable
with a use-after-move.

**Effect on the corpus.** `compiler/lexer_state.sha` no longer fails the Arena
ownership gate; it now stops one stage later at the MIR→IR borrow check
(`[ARENA BORROW CONFLICT] … move conflicts with live borrow 0`), which is a
separate defect. `compiler/combined.sha` still fails the Arena gate, but with the
projected-field-move class instead of `UseAfterMove`.

**Post-change re-measurement (task #79, measured 2026-11-04).** All 11 cells of
`tests/sh_uni01_branch_join.rs` are green (the two end-to-end cells needed a
CRLF→LF normalization of the program's stdout, which is what the G3 harness
already does). Ownership regression after the change: **251 cells over 19
targets green, 0 failed** (`--lib ownership_guard` + 18 ownership/arena/NLL/CLI
targets), plus **149 cells over 16 further targets green, 0 failed** (switch /
import / parity-v2 / ffi-pointer / field-store / projection / gate-halt / stress
/ drop-injection families). **G2 verdict parity is unchanged**: re-running
`--compare` over all 146 corpus programs produced a byte-identical table to the
pre-change one (`.temp/uni_parity/verdict3_pre_bj.tsv` vs `verdict3.tsv`), so the
repair neither loosened nor tightened any corpus verdict. **G3 paired-runtime
over the whole corpus is unchanged**: 146/146 selected, 143 agreements (117
clean-run, 25 agreed refusals, 1 agreed non-zero exit) and the same 3 named
mismatches (`compiler/combined.sha`, `compiler/lexer_state.sha`,
`src/stdlib/شبكة.sha`); record
`target/e2e-sweep/sh_uni01_runtime_parity_146_000_146.txt`. The corpus blockers
are filed as task #80.

**Correction to that G2 sentence (measured 2026-11-04, AO-BRANCH-JOIN-02 run).** The
G2 re-measurement described above did not actually happen. `sweep_compare.sh` was
called from a chain that had sourced `./setup_env.sh` first, and that script puts
`A:/wtd/wtd/w64devkit/bin` at the front of `PATH`; `mkdir` from w64devkit does not
understand the Git-bash mount path `/a/…`, so `mkdir -p "$WORK"` failed, the next
line `cd "$WORK" || exit 1` aborted the sweep before it wrote a byte, and the chain —
which had no `set -e` — still printed `G2 DONE`. The later `diff` then compared the
untouched 2026-11-04 20:41 table with a copy of itself and "found it byte-identical".
Verdict: the AO-BRANCH-JOIN-01 G2 claim was an artifact, not a measurement. It is now
measured for real, over both repairs together, in §11. The instrument is
`.temp/uni_parity/run_g2.sh`: it drops the `setup_env.sh` sourcing (the sweep only needs
the prebuilt `target/debug/shahin.exe` and Git's own coreutils), deletes
`verdict3.tsv` before the run, and refuses to report a result unless a fresh 146-row
table comes back — an aborted sweep can no longer look like a completed one.

## 10. AO-BRANCH-JOIN-02 — control flow and ownership (stage 1 of the master program)

The master program names the next defect class: *sequential analysis* that does
not distinguish Returns / Breaks / Continues / FallsThrough. AO-BRANCH-JOIN-01
made the branch join divergence-aware, but only for `رجع`, and only through a
static predicate. Measured state at entry to this stage:

* `اكسر` and `اكمل` are lexed (`src/lexer.rs:342-344`) and converted to
  `Node::BreakStatement` / `Node::ContinueStatement` (`src/convert.rs:270-275`),
  and `src/ownership_pass.rs` has **no override for either** — both are leaves to
  the default walk, so the pass treats the statements after them as if control
  continued through them, and treats a loop as if its body always fell through to
  the back edge.
* `check_loop_body_moves` documents the consequence itself (line 236): "an
  unconditional `اكسر` would let Rust accept the program, because the back-edge
  becomes unreachable. This pass does not prove exit reachability, and the
  program charter forbids accepting under uncertainty, so the move is reported
  anyway." So the loop rule is deliberately conservative — but the *state* after
  a loop is still whatever the body's linear walk happened to leave behind, which
  both invents state (moves attributed to paths that broke out earlier) and drops
  state (the zero-iteration path, and every `اكسر` path, are never joined at the
  after-loop point).
* the live loop node for `طالما` / `كرر` is `Node::LoopExpression`
  (`normalizer.rs::while_to_loop`, `src/normalizer.rs:166`), not
  `Node::WhileStatement`; `لكل` reaches `Node::ForStatement`
  (`src/convert.rs:276`) and the C-style form reaches
  `Node::CStyleForStatement` (`src/convert.rs:722`). Same lesson as §9: the fix
  belongs on the paths programs actually take.

## 11. AO-BRANCH-JOIN-02 — closure: contract, implementation, evidence, review

Stage 1 of the master program, closed 2026-11-04. One file changed:
`src/ownership_pass.rs`.

### 11.1 Contract

A region ends in exactly one of four ways — **Returns**, **Breaks**, **Continues**,
**FallsThrough** — and the pass must use that fact in both directions:

1. Statements after a region-ending effect are unreachable and contribute no state.
2. A `اكسر` path contributes its end state to the **after-loop** join; an `اكمل`
   path contributes to the **back edge**; a return path contributes to nothing inside
   the function.
3. The after-loop join also contains the **loop entry** state, because a loop may run
   zero times.
4. No exclusion may weaken the gate: every move reachable at a join is still a move
   there, and the pinned loop-transfer rejections (`tests/ownership_loop_move.rs`,
   `ownsec_10`) stay rejected.

### 11.2 Measured surface (cell `shuni02_01`)

`طالما` produces exactly one loop node, `Node::LoopExpression`; `لكل` produces
`Node::ForStatement`; `اكسر` / `اكمل` are visible to the pass as
`BreakStatement` / `ContinueStatement` leaves. So the repair had to cover four loop
forms (`LoopExpression`, `WhileStatement`, `ForStatement`, `CStyleForStatement`) and
four branch forms (`ConditionalExpression`, `IfStatement`, `IfExpression`,
`MatchExpression`) with one rule each, not one rule per construct.

### 11.3 Implementation

* `enum Flow { Live, Return, Break, Continue }` on the pass — how the region currently
  being walked leaves the point after it.
* `struct LoopFrame { break_states, continue_states }` and a `loop_frames` stack; a
  leaf publishes its state **once**, to the innermost frame (`handle_break` /
  `handle_continue` / `push_break_state` / `push_continue_state`). Nothing else
  publishes, which is what stops a diverging arm from being counted twice as it
  propagates outward.
* `begin_region` / `end_region` — a region that fell through resumes the flow it
  arrived with; a region that *left* keeps propagating, so a `رجع` inside an arm inside
  a body reaches the loop boundary instead of stopping at the arm's tail. This is what
  fixed the three AO-BRANCH-JOIN-01 cells that regressed when the model first landed.
* `visit_block_statement` stops walking at the first statement it cannot reach — the
  sequential-analysis defect the stage names.
* `walk_loop_region` gives every loop form the same shape: snapshot the loop head,
  open a frame, walk the body as a region, then `finish_loop`.
* `finish_loop` builds `body_side` = (body tail, only if reachable) ∪ break states ∪
  continue states; `post` = union of `body_side` feeds the AO-LOOP-MOVE-01 transfer
  check (the rule is unchanged and still conservative by choice); the after-loop state
  = union of `entry` ∪ `body_side`; then `project_state_to_entry` removes the locals the
  body declared, so a loop join never publishes a name the loop head did not know.
* `visit_branch_arm` / `close_arm_region` / `join_fallthrough_states` replace the
  syntactic `body_diverges` predicate everywhere: an arm is diverging when the walk
  actually left it, whatever the leaf looked like. When no arm falls through, the entry
  state is restored and the flow is marked as "this region left".
* Function bodies reset and restore both `flow` and `loop_frames`, so a `اكسر` cannot
  leak from one function into another.

### 11.4 Evidence

* Contract `tests/sh_uni01_branch_join_02.rs`: **13/13** — 6 must-reject cells
  (`_02…_05`, `_08`, `_09`, including the pinned transfer cell), 4 must-accept precision
  cells (`_06`, `_07`, `_10`, `_11`), the surface probe, and two end-to-end CLI cells
  (`_14` refused on both routes, `_15` runs on both routes and prints identically).
* AO-BRANCH-JOIN-01's contract `tests/sh_uni01_branch_join.rs`: **11/11** — no loosening
  of the join the previous stage witnessed.
* Post-change family run (`.temp/uni_parity/suite_branch_join_02.log`, section A):
  **240 cells over 23 targets, 0 failed** — the two contract files plus
  `ownership_loop_move` (6), `sh_ownsec_01_adversarial` (36), `arena_loop_scope_drop`
  (12), `cli_ownership_loop_cells` (5) and the ownership/arena/NLL/CLI/drop families,
  ending with `e2e_execution_sweep` (7 passed, 3 ignored).
* Wider sweep of the whole ownership/arena/e2e family set: **82 targets, 719 cells,
  1 failure** — and that single failure is not a behaviour regression: see 11.5.
* **G2 verdict parity, freshly measured** (`.temp/uni_parity/suite_g2.log`): all 146
  corpus programs re-run through `--compare`, table rewritten and verified at 146 rows,
  **136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 VERDICT_SPLIT — byte-identical to the
  pre-repair baseline**. Because the BJ-01 re-measurement never actually ran (§9
  correction), this table is the first real measurement covering **both** repairs
  together: neither removed a corpus rejection nor added one.
* **G3 paired runtime over the whole corpus** (`--ignored`, 146/146 selected):
  **143 agreements** (117 clean-run/clean-run, 25 pre-gate/pre-gate, 1
  exit-nonzero/exit-nonzero) and the **same 3 mismatch files** as before the change —
  `compiler/combined.sha` (legacy CODEGEN-LLC vs arena ownership-phase refusal),
  `compiler/lexer_state.sha` (legacy ACCESS-VIOLATION vs arena
  `[ARENA BORROW CONFLICT] move conflicts with live borrow 1`, re-measured directly on
  `--arena`), `src/stdlib/شبكة.sha` (legacy CLEAN-RUN vs arena `[SH-IR-LAYOUT]`).
  Record: `target/e2e-sweep/sh_uni01_runtime_parity_146_000_146.txt`. The G3 test
  asserts zero mismatches, so it stays red on purpose until those three are closed
  (task #80) — that red is the pinned state, not a new regression.

### 11.5 One pinned absence had to move (adjudicated, not hidden)

`e2e_arena_if_return_join_false_rejection_is_pinned` asserted that the Arena route
must keep *refusing* `tests/e2e/fixtures/ownership_if_return_join.sha`
(`Class::PreGate`), and its own message said "promote this fixture to `SMOKE_CELLS`
when fixed". The stage-1 join fixed exactly that false rejection; the cell measured
`arena = CLEAN-RUN` against `legacy = CLEAN-RUN`, both printing `مرحبا`. Following the
instruction written into the pin: the fixture is now a smoke cell with a golden
(`tests/e2e/golden/ownership_if_return_join.txt`), and the test is
`e2e_arena_if_return_join_parity_is_guarded`, which asserts both routes run and print
the same bytes. No pinned rejection of *unsafe* code was flipped — `ownsec_10`,
`ownership_loop_move` and the `_02…_05/_08/_09` must-reject cells all still reject.

### 11.6 Boundaries the pass still does not cross

* Non-terminating loops are not modelled and back-edge reachability is still not
  proved: `check_loop_body_moves` keeps reporting a body transfer even when an
  unconditional `اكسر` would make the back edge unreachable. That conservatism is
  deliberate and is what those pinned cells ratify.
* `join_fallthrough_states` uses `Flow::Return` to mean "this region left", not
  literally `ارجع`; the distinction matters only to the tail that is being skipped.
* `اكسر` / `اكمل` outside a loop leaves the pass with no frame to publish to, so the
  state is dropped rather than joined. Measured: both routes refuse such a program at
  the semantic stage — legacy `[errorE20007] 'اكسر' خارج الحلقة` and the Arena core
  with the same `'اكسر' خارج الحلقة` under "أخطاء التحليل الدلالي (Arena)" — and no
  executable is produced, so the gap cannot reach an owner-visible tail. Probe
  `.temp/uni_parity/probe/break_outside.sha`.
* Stage 2 (ownership↔MIR proof) has not started; the Arena core is **not ratified**.

### 11.7 Stage-1 verdict

Solid: the branch join and the loop join now decide ownership from one control-flow
model that separates Returns / Breaks / Continues / FallsThrough, on every branch and
loop form real programs reach; the sequential walk no longer executes statements past a
region that ended; 240 family cells plus 24 contract cells green; the corpus verdict and
runtime agreement numbers are unchanged by the repair.

Not done: the three corpus mismatches (combined / lexer_state / شبكة) still separate the
two routes, `اكمل` / `اكسر` back-edge reachability is still conservatively unproved, and
the ownership↔MIR proof (stage 2) is ahead.

### 11.8 Instrument finding that changes how §2–§4 must be read (measured in stage 2)

While building the stage-2 instrument (`.temp/uni_parity/stage2_decision_source.sh`),
one absolute source path produced **different Arena verdicts depending on the working
directory**: from `/tmp` or from the sweep's `out/sweep` directory the run stops before
the ownership phase with `تعذر إيجاد الملف: compiler/span`, from the repo root the same
run reaches MIR. The self-hosting corpus programs import by **cwd-relative module
path**, so their semantic verdict is a function of the directory the compiler was
started in, not only of the source.

Consequences, stated precisely:

* The G2 sweep (`sweep_compare.sh`) has always run with `cd "$WORK"` — every row of
  `verdict3.tsv`, baseline and fresh alike, was produced from a directory where the
  self-hosting programs cannot resolve their imports. The **differential** claim in
  11.4 stands (same configuration before and after, so the repairs changed nothing);
  the **absolute** reading — "136 programs agree" as a capability statement — does
  not. A large share of those agreements are agreements-in-import-failure.
* The G3 harness has the same property: `spawn_compiler` runs each cell with
  `.current_dir(cell_dir)` (`tests/e2e_execution_sweep.rs`), so corpus programs that
  import by relative path are refused before MIR on **both** routes and land in the
  25 "pre-gate/pre-gate" agreements. The 117 clean-run/clean-run pairs are real
  behavioral parity; the pre-gate pairs are parity in a degraded configuration.
* Fixing this is a stage-2/6 requirement, not a harness cosmetic: a compiler whose
  verdict depends on the process working directory is a decision-source problem for
  the IDE/LSP too (the editor has no cwd at all). Tracked as task #85.

The stage-2 baseline, measured from the repo root where imports resolve, is therefore
the first honest read of where ownership is decided on the Arena route: **146 programs,
`--arena --dump-gate-report --stop-after mir`** —

| stage the Arena route stopped at | count |
| --- | --- |
| reached MIR, ownership pass accepted | 120 |
| refused before the ownership phase (semantic) | 23 |
| refused by the Arena ownership pass | 2 (`combined.sha`, `diagnostic.sha`) |
| passed ownership, refused at the MIR→IR borrow check | 1 (`lexer_state.sha`) |

and the MIR-level `ownership_gate` reported **ACCEPT for all 120** programs the pass
allowed to reach MIR, with **zero** programs the gate rejected after the pass accepted,
and no `[OGA-*]` code emitted anywhere on the Arena route. So today the Arena route
produces **one** ownership result — but three components can still speak about
ownership on it (the pass, the gate, the MIR→IR borrow check), and stage 2 has to show
that the gate is confirmation rather than a second authority, and decide where the
`lexer_state` class of conflict belongs.


## 12. Stage 2 — ownership has ONE decision source (measured 2026-11-05)

Instrument: `tests/sh_uni02_decision_source.rs` (10 cells; 7 run by default,
`sd2_05`/`sd2_06`/`sd2_09` are corpus sweeps marked `#[ignore]`), plus
`.temp/uni_parity/stage2_post_repair_sweep.sh` for the CLI-side read.

### 12.1 Contract

The decree forbids a second semantic analyzer (rule 1), an ownership bypass
(rule 4), two diagnostic models (rule 8), a silent fallback between engines
(rule 10) and IDE-held semantic authority (rule 7). Stage 2 turns that into three
measurable properties of the Arena route:

* **P1 — one engine, one configuration.** The same ownership question gets the
  same answer from the same code, whichever surface asks it, because every
  surface hands that code the same inputs.
* **P2 — no contradiction.** No site may accept what another site refuses, and a
  refusal may only ever move *earlier*, never be *added*. This is the safety
  direction plus the no-false-reject direction, stated separately.
* **P3 — one diagnostic model.** Every refusal that is an ownership verdict
  carries a stable code and an exact span, wherever it is produced.

Measurement rule that shaped the whole stage: agreement observed through a
first-halt-wins pipeline is not evidence. The CLI stops at the refusing site, so
the sites below it never speak and "0 programs decided twice" is a property of the
pipeline, not of the engine. The instrument therefore runs all five sites for every
program regardless of what an earlier site decided.

### 12.2 The five sites, measured on the real corpus

123 corpus programs (`compiler/`, `src/stdlib/`, `tests/ast_100/`) analyze cleanly
in-process; the rest are semantic refusals upstream of ownership and are not counted
as ownership verdicts. Every row below counts the walk in its **configured** form
(span table over a resolver-converted tree), which is what the CLI runs after §12.4 —
so this table describes the engine, while §12.6 describes what the shipping route did
before and after.

| pair (configured walk vs the rest of the route) | count |
| --- | --- |
| refused by two or more sites | 3 (`combined`, `diagnostic`, `lexer_state`) |
| walk refuses and the gate refuses | 2 (`combined`, `lexer_state`) |
| walk refuses, gate accepts | **0** |
| `nll` or the MIR→IR borrow check refuses while the walk stays silent | **0** |
| the gate refuses while the walk stays silent | 1 (`diagnostic` — and lowering refuses it too) |
| both accept | 120 |

`sd2_06`: of the 107 programs the terminal authority actually ruled on,
**0 orphans** — no site in the route refuses a program the gate accepts. That is the
measured reason the gate, not the AST walk, is the candidate for the single terminal
authority: its input is the artifact the backend consumes and its Accept set subsumes
every earlier refusal on this corpus. The converse also holds: the walk alone is sound
but incomplete, so it cannot be the only authority either.

Two readings of that table matter for the decision stage 2 is supposed to close:

* The MIR-level ownership sites (`nll::validate_nll` + `validate_moves`, and
  `check_arena_borrow_conflicts`) refuse **nothing** the configured walk does not
  already refuse on this corpus. They are redundancy on the safety axis today.
* The gate's single walk-independent refusal is `compiler/diagnostic.sha`, whose MIR
  exists only *partially* — lowering reported one error and produced 11 functions. The
  gate refusing an incomplete artifact is the lowering gap speaking through the gate,
  not an ownership fact the walk missed. That is why AO-CAPABILITY-AT-LOWERING-01
  (#88) has to be closed before "the gate is strictly stronger than the walk" can be
  claimed as a property rather than as an artifact of a half-built MIR program.

### 12.3 What the second decision source actually was

It was **not** a sixth site. It was site 1 running in two different configurations,
and the axis was not the span table alone but the tree the table was built from:

| surface | conversion | span table handed to the walk | effect |
| --- | --- | --- | --- |
| CLI (`--arena`) before this stage | `convert_program` = `NullResolver` → every node span is `Span::dummy()` | not handed at all | walk accepts |
| LSP / editor | `convert_program_with_resolver` + `ManagerResolver` (`src/lsp/lint.rs:112`) | handed (`src/lsp/lint.rs:188`) | walk refuses |
| `ownership_guard` suite | resolver-backed (`src/ownership_guard.rs:40`) | handed (`src/ownership_guard.rs:82`) | refuses |
| `--compare` harness | `convert_program` (`src/regression_harness.rs:480`) | **no ownership site at all** | silent |

The NLL last-use rule is a *position* ordering, so a walk that receives an all-dummy
table is not merely less informative, it is a weaker analyzer wearing the same name.
`compiler/lexer_state.sha` is the witness: the same `OwnershipPass` on the same
program accepted with dummy positions and refused with real ones (2 diagnostics, the
moves at lines 45 and 49 against borrows live at 44 and 48), while the editor showed
`E-BORROW-CONFLICT` and the gate refused. P1 was violated; P2 happened to hold.

### 12.4 Implementation

Two repairs, both inside the shipping route, plus one observability hook:

* **AO-SPAN-SINGLE-SOURCE-01** (`src/main.rs`, arena branch): the arena route now
  registers the source with a `SourceManager`, converts with
  `convert_program_with_resolver` through a CLI-local resolver, so every arena node
  carries real line/column. This is also the first time rule 8 is satisfiable on the
  shipping path: a walk refusal now prints with the position it happened at.
* **AO-OWNERSHIP-SINGLE-CONFIG-01** (`src/main.rs`): `ownership.set_spans(spans)`
  before `ownership.run(...)`, so the walk runs in the configuration the LSP and the
  certified guard already use.
* **`[SH-UNI-WALK] verdict=… diags=…`** on stderr at the walk: pure observability, it
  decides nothing. It exists because the CLI's Arabic output is inconsistently
  encoded through the console codepage, so an ASCII oracle is the only reliable way
  for a cross-surface test to read the walk's verdict out of the real binary.

Four cells were restated rather than patched around (fix-vs-restate discipline):

* `sd2_07` asserted "the walk is silent where the terminal authority refuses" — that
  was a *configuration* defect, not incompleteness, so it now asserts the positive
  contract (configured walk refuses, gate agrees) and keeps the silent unconfigured
  walk as the standing witness of what was fixed.
* `sd2_08` asserted the editor's `E-BORROW-CONFLICT` came from the legacy mirror.
  **Withdrawn.** It was an artifact of this instrument running the walk in a
  configuration the editor does not use. Re-measured: the finding is rendered from
  the unified walk — the message template lives only in the arena channel
  (`src/lsp/lint.rs:365`), the editor reports exactly as many `E-BORROW-CONFLICT`s as
  the configured walk produced, and its ranges (lines 44, 48) are the walk's spans.
* `sd2_09` compared two harness configurations; it now compares **surfaces**: the real
  compiler binary's walk verdict against the in-process walk, per corpus program.
* `sd2_10` (new) pins the repaired configuration in `src/main.rs` itself, because a
  dummy-span conversion is invisible in a verdict table until it changes one.

This is the second self-inflicted measurement artifact on this stage-line — after the
analyzer-pool `take()` that made 80 programs look unsupported — and the lesson is the
same both times: **a harness may not attribute a verdict to a surface it did not
replicate.**

### 12.5 Evidence

* Stage-2 cells: `sd2_01`–`sd2_04`, `sd2_07`, `sd2_08`, `sd2_10` green (7 passed,
  0 failed). `sd2_05`, `sd2_06`, `sd2_09` green under `--ignored`.
* `sd2_09` after the repair: **123 programs compared, 0 with no oracle (the walk is
  reached by every one of them under `--arena --stop-after mir`), 0 cross-surface
  splits** — the shipping binary and the in-process configured walk answer identically
  on the whole analyzable corpus.
* `sd2_05` crosstab after the repair: walk+gate refuse 2, walk refuses/gate accepts 0,
  MIR-only refusal 1 (down from 2), both accept 120.
* Family sweep (24 targets, 240 cells) re-run after the repair: **240 passed,
  0 failed**, identical to the AO-BRANCH-JOIN-02 baseline — no ownership, arena,
  loop, drop or CLI cell moved.
* G2 re-measured fresh (146 rows, self-verifying wrapper): 136 `AGREE` /
  10 `SAME_VERDICT_DIFF_SET`, byte-identical to the baseline table. Read it as
  "unchanged", not as "ownership parity proved": §12.6 shows `--compare` never runs an
  ownership site.
* **G3 paired runtime, full-corpus coverage, 13 windows (`§12.7-7` explains why windows).**
  Merged records: `.temp/uni_parity/g3_post/ALL_ROWS.txt` —
  **146 rows, 0 `spawn-failed`, 143 MATCH, 3 MISMATCH**, and the three are exactly the
  programs pinned since AO-BRANCH-JOIN-02:

  | program | legacy | arena | stage 2 effect |
  | --- | --- | --- | --- |
  | `compiler/combined.sha` | CODEGEN-LLC | PRE-GATE | unchanged refusal, now issued by the configured walk with spans |
  | `compiler/lexer_state.sha` | ACCESS-VIOLATION | PRE-GATE | refusal moved *earlier* (walk, not MIR borrow check) — P2's allowed direction |
  | `src/stdlib/شبكة.sha` | CLEAN-RUN | CODEGEN-IR | unchanged; not an ownership verdict — the gate says Accept and the backend refuses (`§13`, stage 3) |

  Per-window results (one log per window, `selected` sums to 146): w0 mm=2, w12 mm=1,
  w24–w144 mm=0. No program that matched before now mismatches, and no new mismatch
  appeared; the runtime-parity count is 143/146, the same as the stage-1 baseline with
  the tail now actually executed instead of recorded as `spawn-failed`.

### 12.6 The shipping route, stage by stage, before and after

Same 146-program corpus, same command (`shahin --arena --dump-gate-report
--stop-after mir`), run from the repo root (§11.8 — anywhere else measures import
resolution, task #85). Table: `.temp/uni_parity/stage2_decision_source_post.tsv`.

| where the Arena route stopped | before | after |
| --- | --- | --- |
| refused before the ownership phase (semantic) | 23 | 23 |
| refused by the ownership walk | 2 | 2 |
| walk accepted, refused at lowering / NLL | 1 | 1 |
| reached MIR, walk accepted, gate ruled | 120 | 120 |
| gate verdict on those 120 | ACCEPT ×120 | **Accept ×120, `[OGA-*]` emitted nowhere** |

The one behavioral difference is *where* a refusal happens, not whether it happens:
`compiler/lexer_state.sha` used to pass the walk on dummy positions and be stopped
later at the MIR→IR borrow check; now the walk stops it, with spans, in the same
configuration the editor uses. No program that was refused is now accepted, and no
program that was accepted is now refused.

This also corrects §11.8's row labels: that instrument had no oracle, so "refused by
the Arena ownership pass: 2 (`combined`, `diagnostic`)" conflated a walk refusal with
a refusal at the next site. With the oracle the walk's own refusals are `combined.sha`
and `lexer_state.sha`, and `diagnostic.sha` has always been a *lowering* refusal —
which is the point of AO-CAPABILITY-AT-LOWERING-01 (§12.7): the message that stops it
talks about the ownership model while coming out of the MIR producer.

### 12.7 Boundaries — what stage 2 does not claim

1. **The terminal authority still has no positions.** The gate input on the Arena
   route is built with `arena: None, root: None, spans: None` (`src/main.rs:1910-1928`).
   It rules correctly (120 Accept, 0 orphans against every other site) but cannot
   attach a span, so rule 8 is met by the walk and the editor and *not* by the site
   that actually gates shipping MIR. Filed as AO-GATE-NO-POSITIONS-01 (#87).
2. **Three components can still speak about ownership** on one route — the walk, the
   MIR→IR borrow check, the gate. Stage 2 proved they do not contradict and that the
   walk is configured identically everywhere; it did not prove there is only one
   component. Collapsing them is the remaining half of this stage's decision.
3. **An ownership verdict is emitted inside lowering** (`src/arena_to_mir.rs:1371-1377`,
   projection/element move, keyed on a node id, no code, no span). Filed as
   AO-CAPABILITY-AT-LOWERING-01 (#88).
4. **The editor sees only site 1.** It now agrees with the compiler on what it sees,
   but a program refused only by a MIR site is invisible in the editor — a coverage
   gap, not a competing authority. Filed as AO-IDE-OWNERSHIP-AUTHORITY-01 (#89, with
   #71–#74).
5. **`--compare` never asks the ownership question.** `regression_harness` contains no
   call to the walk or the gate and converts with `NullResolver`, so G2's 136/10 is
   unchanged by this repair *because it could not have been changed by it*. Stage 6's
   comprehensive comparison must compare routes that both run the unified chain.
   Filed as AO-COMPARE-HARNESS-NO-OWNERSHIP-01 (#86).
6. Verdict parity is still not codegen parity, runtime parity is still cwd-dependent
   (#85), the Arena route is **not ratified**, and Legacy stays in place.
7. **Two instruments in this slice were measuring less than they reported, and both
   were fixed by measurement rather than by reading the code.** (a) The single-process
   G3 over all 146 programs exhausts process-spawn resources near row 110: the last 36
   cells are recorded as `UNCLASSIFIED|spawn-failed` on *both* sides, which the
   histogram prints as `MATCH` — the run reported `selected=146 mismatches=3` while
   only 110 programs had actually been executed. G3 is therefore measured in
   12-program windows from now on (`.temp/uni_parity/run_g3_windows.sh`, one log and
   one record per window). (b) `setup_env.sh` handed the linker only `dummy_libs` plus
   the LLVM import libs, with no Visual Studio/Windows SDK runtime — enough for
   Shahin's own binaries, not enough for dependency build scripts. It stayed invisible
   while `target/` was warm; after the directory was cleared every build died on
   `lld-link: error: undefined symbol: exit / memcpy / strlen / __CxxFrameHandler3`.
   `setup_env.sh` now mirrors `setup_env.ps1` §2b/§4/§6 (MSVC + SDK `ucrt`/`um`
   discovery, real runtime libraries first in `LIB`, `/LIBPATH` in 8.3 form, `vcruntime
   .lib`/`ucrt.lib`/`msvcrt.lib`, and pre-generated stub artifacts). Consequence for
   these numbers: the binaries used by the earlier G2/G3 evidence were linked with the
   stub-only runtime, so both instruments are re-measured end-to-end under the corrected
   build before stage 2 is called closed (#91).

### 12.8 Stage-2 verdict

Solid: the ownership engine has one configuration on every surface that runs it
(123 programs, 0 cross-surface splits between the shipping binary and the in-process
walk); the five sites do not contradict (0 orphans in 107 gate-ruled programs,
walk-refuse/gate-accept = 0); refusals can only move earlier, and on the whole corpus
exactly one did; the walk's refusals now carry exact spans on the CLI, which they never
did; the IDE's borrow finding is proven to come from the unified chain rather than
from the engine scheduled for deletion; 240 family cells and a fresh G2 table are
unchanged.

Not done: one component instead of three (§12.7-2), positions on the terminal
authority (#87), the ownership-shaped refusal inside lowering (#88), the editor's
coverage of MIR-level refusals (#89), an ownership-bearing comparison for stage 6
(#86), and the cwd dependency that still degrades every absolute capability number
(#85).

### 12.9 Where the single authority must live — the decision this stage produces

The measurement points at one placement, and it is not the one the stage started out
suspecting:

* On the **default (legacy) route** the AST walk is not run at all — `main.rs` has
  exactly one `OwnershipPass` call site, in the Arena branch. Ownership there is decided
  once, by the gate, on shipping MIR. So a walk-free pipeline is already how the shipping
  compiler decides ownership; the Arena route is the one carrying two.
* On the **Arena route**, `sd2_06` shows the gate's Accept set subsuming every earlier
  refusal (0 orphans in 107 ruled programs), and §12.2 shows the two MIR-level
  ownership sites adding **no** refusal the configured walk does not already add.
  So of the five sites, the two MIR checks are redundancy on today's corpus, the walk
  is a positioned pre-check whose refusals the gate also reaches, and the gate is the
  only site whose Accept decision has never been contradicted.

The decision is therefore: **the gate is the single ownership authority for the unified
core; the walk stays as the AST-level fail-closed check (earliest refusal, exact
positions, the only thing the editor can run); the MIR-level `nll::validate_moves` and
`check_arena_borrow_conflicts` become validation assertions of the gate's own
invariants, not independent refusals.** That keeps rule 4 (no ownership bypass) intact —
nothing is loosened, every program the walk stops is a program the gate also stops —
and it removes two halting authorities rather than adding a third.

It is deliberately **not implemented in this slice**, for two reasons that are
themselves part of the contract: the redundancy is measured on 123 analyzable corpus
programs, not on the language; and the gate cannot yet render a position
(`spans: None`, #87) or a stable code (#90), so retiring the sites today would replace
three partially-instrumented authorities with one under-instrumented one. The order
that satisfies the decree is: give the gate positions and codes (#87, #90) → prove
structural equivalence of the artifacts the sites read (stage 5) → demote the two MIR
sites to assertions → then, and only then, is "one decision source" a statement about
components rather than about configurations.

## 13. Stage 3 — backend and runtime execution correctness (contract, opened 2026-11-05)

Stage 2 established that the ownership question has one answer per program. Stage 3 asks
the question the decree actually cares about: **does the unified core execute what it
accepts?** The standing rule applies verbatim — *identical output is not proof of correct
execution*, and *refusing a program is not compiler success; the refusal itself may be the
bug*. Both halves bind this stage: a `PRE-GATE` agreement between two routes that both
refuse a valid program is a shared defect, not a parity win.

**Contract.**

* **E1 — an accepted program must produce an executable.** If the terminal authority says
  `Accept`, no later stage may stop the program on a capability the frontend already
  proved. `[SH-IR-LAYOUT]`-class refusals after `verdict=Accept` are stage-3 defects by
  definition, not "backend limitations".
* **E2 — repairs sit on the path the program takes.** Root cause first, measured on the
  real route (the owner's rule for `visit_conditional_expression` generalises): no fix in a
  lowering branch the corpus never reaches, no formal repair of a side surface.
* **E3 — the whole error class, not the program.** Each repair must add a fail-closed check
  or a witness that makes the *class* impossible to reappear silently, in the style of
  DEBT-E2E-01 (refuse to guess a layout rather than default a field to slot 0).
* **E4 — execution evidence is behavioural.** Correctness is shown by what the built
  program does (stdout, exit code, allocation/deallocation counts where measurable), not by
  an IR diff. `--compare` cannot supply this while it never runs the unified chain (#86).
* **E5 — no ratification through this stage.** Stage 3 may close only when the corpus
  mismatch set is empty or every surviving difference is adjudicated as a *legacy* defect
  with a witness; Legacy stays in place regardless.

**Order of work, with what is already measured.**

1. `src/stdlib/شبكة.sha` — `legacy CLEAN-RUN` vs `arena CODEGEN-IR`
   (`.temp/uni_parity/STAGE3-01-shabaka-layout.md`). The gate reports `Accept` with all
   five OGA obligations Satisfied (9 drop sites, 9 double-free sites verified) and the
   backend then refuses: `[SH-IR-LAYOUT] cannot resolve the layout of <empty struct_type>
   (field "<aggregate>", value TypeId Some(11))`. This is a *producer* defect — the Arena
   MIR carries an aggregate with no struct name — checked fail-closed at
   `src/mir_to_ir.rs:1547`. Blocking instrument: on the Arena route `--dump-after <path>`
   is a silent no-op (the branch returns before `src/main.rs:2664`), so the MIR cannot be
   read today; fix the instrument before theorising about the cause.
2. `compiler/combined.sha` — `legacy CODEGEN-LLC` vs `arena PRE-GATE` (projected-field
   move; #80). Both sides exit 1, so neither route executes this program: under E1 the
   arena refusal is the suspect, not the parity.
3. `compiler/lexer_state.sha` — `legacy ACCESS-VIOLATION` vs `arena PRE-GATE` (#80). The
   arena route now refuses it correctly and early (stage 2), but the legacy route
   *executes a program that violates memory*; that is a legacy defect and it is the reason
   the unified core must win, not a reason to relax the walk.
4. AO-ARENA-IFLET-SILENT-DROP-01 (#77) — an arm discarded by Arena lowering is an
   execution-correctness defect of exactly this stage's class, and it is silent.
5. AO-PRINT-I1-ABI-01 (#55) — a boolean handed as `i1` to a `void(i64)` callee on both
   paths: an ABI defect no ownership instrument can see.

### 12.10 Closure review of stage 2

Reviewed against the four things the master program requires of a stage — a clear
contract, an implementation, evidence, and a closure review — and against what the
measurement actually says.

**Contract:** met as written in §12.1. P1 (one engine, one configuration) is proved by
`sd2_09` over 123 programs against the shipping binary. P2 (no contradiction; a refusal may
only move earlier) is proved by `sd2_06` (0 orphans in 107 gate-ruled programs) and by the
stage map in §12.6 (exactly one program, `lexer_state`, moved earlier; no verdict set
changed). P3 (one diagnostic model) is **met by the walk and the editor and not by the
terminal authority**, which still emits no code and no span — recorded as boundary 1 and
filed (#87, #90), not claimed.

**Implementation:** two repairs, both on the shipping path, both confined to the Arena
branch of `src/main.rs`: AO-SPAN-SINGLE-SOURCE-01 (convert through
`convert_program_with_resolver` with a `CliSpanResolver` over a real `SourceManager`) and
AO-OWNERSHIP-SINGLE-CONFIG-01 (`ownership.set_spans(spans.clone())` before the run). The
first is the one that actually changed behaviour; the second only becomes meaningful
because of it — that ordering was established by measurement, not by reading.

**Evidence:** §12.5 and §12.6, re-measured end-to-end under the corrected build environment
(#91, `.temp/uni_parity/suite_stage2_corrected_env.log`, **243 passed cells, 0 failed**): the
stage-2 target `sh_uni02_decision_source` contributes 10 of them — 7 passed plus its 3 corpus
cells under `--ignored`, including `sd2_09`, which spawns the real binary on all 123
analyzable programs — and the remaining 233 come from the 22 ownership/arena/loop/drop/CLI
family targets. G3 at full 146-program coverage in 13 windows with 0 `spawn-failed` and the
same 3 pinned mismatches; G2 re-run under the corrected build — 146 rows, 136 `AGREE` /
10 `SAME_VERDICT_DIFF_SET`, `cmp`-identical to the pre-AO-BRANCH-JOIN-02 table
(`verdict3_corrected_env.tsv`).

**Review — what this stage really established.** It did not find a second decision source.
It found that the *one* source had been running in two configurations, and that the CLI's
silence was an artifact of feeding it a dummy position table. That is a stronger result than
"one authority exists": it means every earlier "the walk accepts what the gate rejects"
fear was measuring an unconfigured engine. Three consequences carry forward.

1. The instruments, not only the compiler, needed repair. Two of this stage's own
   conclusions were withdrawn (`sd2_08`'s legacy-mirror attribution, §11.8's stage labels)
   because the harness ran an engine in a configuration the surface it claimed to model does
   not use. The rule now recorded in §12.4: a harness may not attribute a verdict to a
   surface it did not replicate.
2. The placement decision (§12.9) is a *decision with prerequisites*, not a change: the
   gate becomes the single authority only after it can carry positions and codes (#87, #90)
   and after stage 5 proves structural equivalence of the artifacts the sites read.
3. Ownership correctness is not execution correctness. The strongest proof in the corpus is
   `شبكة.sha`: the terminal authority returns `Accept` with every obligation satisfied and
   the backend still refuses to emit IR. That is why stage 3 is next and why it is written
   as E1–E5 in §13 rather than as a cleanup list.

**Stage 2 is closed on the ownership question and open on the authority question.** The
remaining ownership-side work is not measurement but restructuring, and it is gated on
#85–#90 and stage 5, in that order.

---

## 14. Stage 3 — repairs, evidence, and what is still not done (measured 2026-11-05)

This section records the stage-3 work item by item, in the order it was forced by
measurement. Every claim below is a measurement of the built binary on this working tree;
the test target that carries each measurement is named, and where a corpus program moved,
the before/after record is named too.

### 14.1 Instrument first: `--dump-after` on the Arena route (#93)

§13 opened with a blocking instrument problem: `--dump-after <path>` was a silent no-op on
the Arena route (the branch returned before the writer), so the MIR that carried the
`شبكة` defect could not be read. The repair hoists the dump above the verdict match on
both routes (`src/main.rs`); there is one writer invocation per route, not two behaviours.
Verified by driving the real binary on both routes and observing a non-empty dump in each
case. This is what made 14.2 findable at all: the shipping MIR showed `struct_type: ""`
on the field read, which named the producer, not the backend, as the defective side.

**Status: closed.** The underlying refusal it exposed is 14.2.

### 14.2 `AO-ARENA-REF-ANNOT-01` (#94) — a `&T` annotation had no rule, so the whole `شبكة` module was refused

`semantic_arena::resolve_annotation_kind` (`src/semantic_arena.rs:3963`) had no case for a
reference annotation. A function taking `ع: &عنوان_IP` therefore typed `ع` as `Unknown`;
the unknown reached the MIR local table, the field read could not name its aggregate, and
`src/mir_to_ir.rs` refused the module fail-closed with
`[SH-IR-LAYOUT] cannot resolve the layout of <empty struct_type>` **after** the ownership
gate had ruled `Accept` with all five OGA obligations satisfied. The legacy engine has
always resolved `&T` (`semantic::string_to_type`), so this is a legacy capability the
unified core lacked — a stage-3 (E1) defect, and a shared-refusal disguised as the previous
G3 `MISMATCH` between `legacy CLEAN-RUN` and `arena CODEGEN-IR`.

Repair: resolve `&T`, `&متحرك T` and `&قوي T` to the same kind as `T`, with the reference
recorded as the annotation's shape rather than as an unknown. Evidence
(`tests/ao_arena_ref_annotation.rs`): `arena_reads_fields_through_a_reference_parameter`
(exit 0, prints 11/33/44), `arena_mir_names_the_aggregate_of_every_field_read` (the MIR's
field read carries `عنوان_IP`, not `""`), `arena_store_through_a_mutable_borrow_argument_is_visible`
(prints 42 — the store is applied), `the_network_stdlib_module_lowers_on_the_arena_route`
(`src/stdlib/شبكة.sha` compiles with no `[SH-IR-LAYOUT]`), and the negative control
`a_conflict_inside_the_call_expression_is_still_refused` (the repair is a typing fix, not a
loosening).

**Status: closed.** Residual: `AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01` (#96) — a
forward-declared struct reached through the new `&T` rule must not intern two TypeIds; it
is filed with the witness and is not claimed fixed.

### 14.3 `AO-TEMPORARY-BORROW-REGION-01` (#95) — a `&متحرك` argument borrowed past the call

A reference passed straight as a call argument registered a borrow with no holder, and
`nll_end_for` extended a holder-less borrow to the borrowed variable's own last use —
which is the access validated next. So the ordinary shape

```text
ف(&متحرك ع)      // borrow for the call
ع = ...          // next write → "MutateWhileBorrowed"
```

was refused. The refusal was the bug. A bare-place argument already had the correct rule
("the borrow lasts only for the call"); the repair gives a reference-typed argument the
same region, tracked by the borrow ids created while visiting the argument
(`src/ownership_context.rs:49,308-330`, `src/ownership_pass.rs:1717,1834`).

Evidence: `a_temporary_reference_argument_does_not_block_a_later_move` (accepted, runs) and
the negative control `a_live_holder_still_blocks_the_conflicting_write` (a holder that *is*
live still refuses), in `tests/ao_mir_borrow_region.rs`.

**Status: closed** on the walk.

### 14.4 `AO-MIR-BORROW-REGION-01` — the same rule was missing at the second site, and it blocked a real self-host module

`src/borrow_check.rs::check_arena_borrow_conflicts` computed borrow liveness with an
explicit "For simplicity, we don't kill (conservative)" comment: once created, a borrow
stayed live for the rest of the function's CFG. After 14.3 the walk accepted the program
and the MIR check still refused it — two sites, two answers, exactly the failure mode the
decree forbids. The corpus program it stopped was `compiler/lexer_state.sha`, a real
self-hosting module.

Repair: a borrow is live at a point iff some local that *holds* it is live there, reusing
the machinery the checker already had for `Drop`; when no path carries a holder the answer
is `None`, and every site turns that into an `UNAVAILABLE` refusal — precision cannot
become a silent accept. The point liveness also counts the block's own terminator uses, so
a holder consumed only by `ف(ر)` / `أرجع ر` is live at every instruction of the block;
without that the new rule would have been unsound (it also closes the same hole in the
pre-existing drop path).

Evidence (`tests/ao_mir_borrow_region.rs`): the positive control
`a_shared_argument_then_a_read_is_accepted` (exit 0, exactly two lines `4`), the negative
control `a_live_unique_holder_blocks_a_read_of_the_same_place` (arena refuses, the walk
rejects), and `lexer_state_is_no_longer_refused_at_the_borrow_stage` (no
`[ARENA BORROW CONFLICT]`, no `[OWNERSHIP GATE] UNAVAILABLE`, exit 0, `[ENTRY-SYNTH]`
present because the module has no parameterless entry — see 14.7).

**Status: closed on the Arena route.** The same program remains a **legacy** defect: see
14.9 (#104) and the G3 movement in 14.10.

### 14.5 `AO-NLL-PARAM-STORAGE-01` (#102) — a parameter has declared storage without markers

`src/detector_nll.rs` required a marker to consider a local's storage declared, so a
parameter local looked like an undeclared target and borrows of it were "outliving"
their target. Repair: `declared = marked ∪ params` (`src/detector_nll.rs:454,759`), with
two unit cells distinguishing a genuinely undeclared local from a parameter. `cargo test
--lib detector_nll` = 10 passed. This is a walk-side false refusal, not a corpus change on
its own; it is what let 14.4's positive control exist without a second region rule.

**Status: closed.**

### 14.6 `AO-EXTERN-RETURN-TYPE-UNKNOWN-01` (#100) — a prelude extern call's result was `Unknown`, and the result local was false-flagged as a missing drop

The prelude's `خارجي` declarations were read by `stdlib_authority::extern_declarations`
for *registration* (name + arity) but the declared return type was not carried into the
Arena front end, so `طول_نص(ن)` produced an `Unknown` result. The unknown result local was
then classified as an owned value with no drop site — a false `E30010`-class refusal on a
program that is correct.

Repair: the single reader now exposes `return_type` (`src/stdlib_authority.rs:117`), and
`semantic_arena::apply_stdlib_extern_return_types` (`src/semantic_arena.rs:689,842`)
applies it on the shipping path. The unsupported boundary is untouched: a declared but
unregistered extern still fails closed with `E20024`.

Evidence: `tests/ao_extern_return_type_unknown_01.rs` —
`a_prelude_extern_result_is_typed_on_both_routes` (both routes exit 0, no
`[OWNERSHIP GATE] UNAVAILABLE`, program prints the expected branch) and
`a_declared_but_unsupported_extern_stays_fail_closed` (non-zero, `E20024`), both iterated
over `[false, true]` for legacy and arena; unit cell
`declarations_carry_the_declared_return_type`; MIR evidence: the result local is
`TypeId(0)` (Number) on both routes instead of `TypeId(11)` (Unknown).

**Status: closed.**

### 14.7 `AO-MAIN-WRAPPER-ARITY-01` (#103) — the synthesized `main` called a parameterful entry with no arguments

`add_main_wrapper` (`src/mir_to_ir.rs`) emitted `call i64 @w_بداية()` regardless of the
entry's declared parameter count. When the entry took a parameter, the generated IR passed
no argument to a function that reads one: undefined behaviour accepted by `llc`, and the
branch taken at run time was whatever the register held. Two consequences were measured:
a test cell "passed" by executing a branch it never deterministically chose, and
`compiler/math.sha` exited non-zero for a reason that was not its code.

Repair: capture `target_param_count` / `target_display_name`; when the count is non-zero,
emit `ret i32 0` with **no call** plus a `[ENTRY-SYNTH]` line on stderr naming the entry and
its arity. The program is then not run through a lying call; the absence of an entry point
is visible instead of silent.

Evidence (`tests/ao_main_wrapper_arity_01.rs`): `default_route_does_not_call_a_parameterful_entry_with_no_arguments`
and `arena_route_does_not_call_a_parameterful_entry_with_no_arguments` read the emitted
module (`output.exe.ll`) and assert the wrapper contains no `call` to the parameterful
entry; `a_declared_parameterless_entry_is_still_called` is the positive control. The S1
cell in `tests/codegen_field_string_owner.rs` was **restated** under this repair: its store
used to sit inside a parameterful entry, so it had been measuring an undefined-behaviour
run; it now declares a real parameterless entry, drives the branch with `1`, and asserts
the sentinel `7` is printed exactly once, with no `[ENTRY-SYNTH]` and no
`0xc0000374`.

**Status: closed.** Residual: the CLI still prints the `4c … LLVM IR` banner before the
ownership stage runs (#99, unchanged).

### 14.8 `AO-GATE-UNAVAILABLE-SILENT-01` (#101) — an `Unavailable` verdict exited with no reason

On both routes the `Unavailable` arm printed nothing, so a gate that could not decide was
indistinguishable from a backend crash. Repair: one renderer,
`gate_unavailable_lines(&report.obligations)` (`src/main.rs`), used by both call sites; it
prints `[code] name — reason (refused: concrete counter-evidence | undecidable: no
authority-grade evidence source)` for every obligation that is not `Satisfied`, and if the
verdict is `Unavailable` with no unsatisfied obligation it says so explicitly ("an
authority input was missing before evaluation") rather than inventing one. Three unit cells
(`gate_unavailable_report_tests`) cover named, failed, and unnamed cases.

**Status: closed.** The larger diagnostic-model gap remains #90 (the CLI still prints the
walk's `Debug` repr) and is **not** claimed by this bridge.

### 14.9 Refuted and newly filed: the legacy route, measured rather than assumed

* **`AO-LEGACY-REF-FORWARD-01` — refuted.** A forwarded `&struct` parameter was believed
  to fail on legacy with `E20001`. Measurement showed the witness named its struct `محلل`,
  which the legacy front end hard-codes as a self-host struct
  (`src/semantic/mod.rs:1408-1510`, `src/ownership.rs:990`); the user's declaration was
  shadowed. With the struct renamed `مسجل`, legacy forwards the parameter and prints 8 like
  the unified core. The fixture and the pin were corrected, the forwarding cell was
  promoted to run by default (`legacy_forwards_a_reference_parameter_to_a_nested_call_too`),
  and the real defect was filed as **`AO-LEGACY-SELFHOST-STRUCT-SHADOW-01` (#105)**.
* **`AO-LEGACY-MUT-BORROW-LIVENESS-01` (#104) — filed.** `lexer_state.sha` is now
  `CLEAN-RUN` on the unified route, but on legacy it still executes and produces
  `ACCESS-VIOLATION`; the pinned `#[ignore]` cell
  `both_routes_refuse_a_use_while_a_unique_borrow_holder_is_live` measures that legacy
  accepts a use while a unique-borrow holder is live. That is a legacy soundness hole, not
  a reason to relax the walk.
* **`AO-LEGACY-REF-STORE-INVISIBLE-01` (#98) — unchanged pin.** Legacy runs a store made
  through a `&متحرك` argument without applying it (prints 41, never 42); the unified core
  prints 42 (14.2). Kept as an ignored legacy pin.

### 14.10 Re-measurement (G2 and G3)

**G2 (verdict parity)** — re-run under the corrected build environment; fresh 146-row
table, `136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 VERDICT_SPLIT`, `cmp`-identical to the
pre-repair table (`.temp/uni_parity/suite_g2.log`). Stage 3 changed no accept/reject
verdict; it changed what happens after `Accept`, which is the point of the stage.

**G3 (paired runtime)** — full 146-program corpus in 13 windows of 12
(`.temp/uni_parity/g3_post/`, baseline preserved at
`.temp/uni_parity/g3_stage2_baseline/`). Stage-2 baseline: 143 `MATCH` / 3 `MISMATCH`
(`combined`, `lexer_state`, `شبكة`). Stage-3 result, rebuilt from the 13 fresh window
records (`build_all_rows.sh`, `ALL_ROWS.txt`, 146 rows): **145 `MATCH` / 1 `MISMATCH`**.
The class histogram is 120 rows `CLEAN-RUN|CLEAN-RUN`, 25 rows `PRE-GATE|PRE-GATE`, and
one mixed row. The complete diff against the baseline is four lines, and every one of them
moves a side of the row out of a refusal into execution (for `combined` that is the arena
side; its remaining legacy failure is a separate defect, 14.14):

| program | baseline | fresh |
| --- | --- | --- |
| `compiler/combined.sha` | legacy `CODEGEN-LLC` / arena `PRE-GATE` | legacy `CODEGEN-LLC` / arena `CLEAN-RUN` (`تم بنجاح!`) |
| `compiler/lexer_state.sha` | legacy `ACCESS-VIOLATION` / arena `PRE-GATE` | `CLEAN-RUN` / `CLEAN-RUN` |
| `compiler/math.sha` | `EXIT-NONZERO` / `EXIT-NONZERO` | `CLEAN-RUN` / `CLEAN-RUN` |
| `src/stdlib/شبكة.sha` | legacy `CLEAN-RUN` / arena `CODEGEN-IR` | `CLEAN-RUN` / `CLEAN-RUN` |

`combined` is the one remaining mismatch and its direction flipped: the legacy route is now
the failing side (`هل_فراغ`, 14.14, `AO-LEGACY-BOOL-MIXED-WIDTH-01`). No pinned failure was
re-labelled, and no program moved from `CLEAN-RUN` to a failure.

### 14.11 Closure review of stage 3 — solid, and not done

*(Written before the self-host repairs in 14.12–14.14. Its `combined` item is superseded;
the revised review is 14.15.)*

Solid, with a named witness for each:

1. Every stage-3 repair above is on a route the corpus uses, not on a side branch (E2).
2. The two region repairs (14.3, 14.4) removed a *false refusal* at two sites and kept a
   negative control at each site, so precision was not bought with silence (E3).
3. The entry-wrapper repair removed an undefined-behaviour call and turned the absence of
   an entry point into a visible `[ENTRY-SYNTH]` fact instead of a silent, arbitrary run
   (E3).
4. The extern-return repair restored a legacy capability that the unified core lacked,
   which is the migration direction the decree requires.
5. G2 is byte-identical, and every G3 change is a program moving from failure to
   `CLEAN-RUN`, not a pinned failure being re-labelled.

Not done, stated plainly:

* `compiler/combined.sha` remains the canonical stage-3 mismatch: the legacy route fails
  at codegen (`CODEGEN-LLC`), the unified route refuses at the gate (`PRE-GATE`). Under
  E1 the unified refusal is the suspect. This is #80's residual and it is open.
  *(Superseded by 14.14: the unified route now builds and runs the program; the mismatch
  flipped direction and is the legacy `هل_فراغ` defect. Kept as the record of what 14.11
  measured.)*
* `AO-ARENA-IFLET-SILENT-DROP-01` (#77) — an arm discarded by Arena lowering is still
  the clearest *silent* execution defect known, and it is not fixed by anything above.
* `AO-PRINT-I1-ABI-01` (#55) — a boolean handed as `i1` to a `void(i64)` callee on both
  paths; no ownership instrument sees it.
* `AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01` (#96) — filed, witness only.
* Legacy holes #104, #105, #98 — measured, pinned, not repaired (the route is scheduled
  for retirement, and repairing it is explicitly not this program's goal).
* The identity of the two site-level region rules (walk vs MIR) is a *contract kept by two
  implementations*, not yet a shared function; §12.9's placement decision is the
  structural fix, gated on #87/#90 and stage 5.
* Stage 3 is **not** a ratification. Arena stays unratified until stages 4–7; the
  `combined` refusal is one concrete reason.

### 14.12 The schedule the lowerer could not place, and where the probe belongs

**`AO-ARENA-SWEEP-MUST-INIT-01` + `AO-ARENA-NLL-PROBE-PRE-ELAB-01`.** After 14.2–14.8 the
Arena route reached the ownership gate on `compiler/combined.sha` and was refused with
144 `DBLFREE-R3` findings. The producer was `drop_all_active_locals`
(`src/arena_to_mir.rs`): it sweeps every owning slot *any* reaching block wrote, at every
`Return`, and "any reaching path" is a MAY analysis. A temporary written in a sibling arm,
or in an earlier loop iteration the exit skips, is not a value at that exit — the sweep
destroyed cells that had never been initialized on that path.

Refusing to sweep those cells was the first attempt and it was wrong in the other
direction: the must-init filter (`definitely_initialized_locals_at_block_end`, applied at
`src/arena_to_mir.rs:1159,1214`) turned the same defect into `OGA-DROP-MISSING-DROP` — 17
leaked locals, measured. Both refusals are correct findings; the *schedule* was what was
wrong. The path-correct site for a local the lexical sweep cannot place is its last use,
and that is exactly what the shared NLL scheduler computes. It has always been the legacy
schedule (`src/ast_to_mir.rs:1033`, before `elaborate_drops` at `:1041`). It now runs on
the Arena MIR that ships — not on a probe's clone — before elaboration
(`src/main.rs:1559-1564`): one destruction scheduler for both routes instead of an Arena
one that approximates it. Where the lexical sweep already placed a site, the last-use drop
runs first and the sweep site is consumed state (`InitState::Uninit`), which elaboration
prunes; the sweep still contributes its `StorageDead` pairing.

The NLL probe itself was validating the wrong object. It ran *before* elaboration, on a
clone whose schedule was rebuilt by the legacy inserter (`src/main.rs:1607-1648`). Both
halves of that placement were wrong: the extra schedule was a second schedule over the
same locals (a `Drop(س)` after `move(س)`), and un-elaborated MIR is un-pruned by
definition — the probe rejected exactly the drops elaboration exists to retire. It now
validates the shipped schedule at the same authoritative point legacy validates
(`ast_to_mir.rs:1041` then `:1070`). `--dump-before` moved above both
(`src/main.rs:1521-1532`) so the artifact named "lowered MIR" is lowering's output, which
is how this defect became readable at the point it is introduced.

### 14.13 Two defects in the shared scheduler, exposed by putting it on the real path

`F-PROJ-DEF1` — a projected store (`س.حقل = قيمة`) was a definition of the whole local in
both `compute_liveness` and the backward last-use scan (`src/nll.rs:92-105,386-408`). The
live range of the struct ended at the field read in front of the store, and the scheduler
placed a whole-local drop there — measured on `compiler/combined.sha` in `تقدم`, where the
analyser state record is dropped between a field read and the field store that follows.
The repair consults `place.is_simple()`: only a whole-place write kills. It is the twin of
#106 (a Copy field read is not a move): the local stays live through a projected
store, and "what counts as a definition" is narrower, not disabled.

`F-WRITE1` — the Call-target branch of the scheduler places the drop on the normal-return
edge of a call that borrowed its argument by `Copy`. The site was `StorageDead` or the end
of the block; a loop-carried accumulator reinitializes itself on exactly that edge
(`x = Copy(مؤقت)`), so the drop landed *after* the store and destroyed the new value —
measured on `compiler/combined.sha` as `استخدام بعد حذف` for `المحتوى` (`اقرا_نص`, insert
index 1 with the store at 0). The repair anchors on the first instruction that writes the
local (`src/nll.rs:2043-2065`).

Both repairs sit in code the legacy route already ran, which is why they are reported as
shared-scheduler repairs and not as Arena workarounds. Witnesses, each run on both routes:
`tests/f_proj_def1_field_store.sha` (prints 12: `ب` becomes `1 + 10`, then the whole record
is read as `1 + 11`) and `tests/f_write1_loop_accumulator.sha` (`أ`, `أ+`, `أ++`, `أ+++`).
Cells: `tests/ao_arena_schedule_cast_contract.rs`.

### 14.14 `AO-RET-CAST-INT-01` and the first clean self-host build on the Arena route

With the schedule repaired, the Arena route passed the gate, the NLL probe and the MIR
validator, emitted the whole module, and then could not assemble it:

```text
llc: output.exe.ll: invalid cast opcode for cast from 'i64' to 'i1'
```

inside `هل_بداية_معرف` — the first function of the lexer, `رجع صحيح`. The MIR dump shows
the constant and the function's recorded `return_type` carrying the *same* TypeId (6,
Boolean); the disagreement is made by the emitter: `operand_to_type` types every
`Constant::Int` as `i64` regardless of the TypeId the constant carries
(`src/mir_to_ir.rs:8219-8220`). One authority says i1, the emitter says i64, and the return
site tried to reconcile them with `bitcast`, which LLVM does not allow. The repair makes
integer-to-integer return conversion a `trunc`/`zext`
(`src/mir_to_ir.rs:7748,7808+`) — the class, at both return sites, not the one literal.
Witness: `tests/ao_ret_cast_int.sha` (`رجع صحيح` / `رجع كاذب`, prints `نعم`), on both
routes. The constant emitter's ignored TypeId is filed as **`AO-ARENA-CONST-INT-TYPE-01`**
(it is also one mechanism behind #55) and is not repaired here: changing the width of
every integer constant is a change to every boolean and enum value the backend emits, and
it needs its own measurement, not a ride-along on a cast fix.

**Result, measured:** `--arena compiler/combined.sha` exits 0; the linked `output.exe`
(206,726 bytes) runs and prints `تم بنجاح!` with exit 0. The G3 record for window 0 shows
the direction flip: `legacy CODEGEN-LLC / arena PRE-GATE` (stage-2 baseline) →
`legacy CODEGEN-LLC / arena CLEAN-RUN` (fresh). The unified core now builds and runs the
compiler's own source better than the route it replaces.

The legacy side of the same source is a *different*, legacy-only defect, filed as
**`AO-LEGACY-BOOL-MIXED-WIDTH-01`**. Measured from the legacy MIR dump and the emitted IR
(`.temp/uni_parity/scratch_combined/legacy2/`): legacy lowering gives the intermediate
`أو` temporaries `TypeId(0)` (untyped) while each comparison gets `TypeId(6)`, so the
emitter allocates i64 slots for the untyped temporaries and writes
`%20 = or i64 %18, %19` with an i1 operand — `llc`: `'%19' defined with type 'i1' but
expected 'i64'` (emitted IR line 586, function `هل_فراغ`); the same function then returns
an i64 value through `ret i1 %26`. It is pinned by the ignored cell
`the_self_host_program_builds_and_runs_on_the_legacy_route`, not repaired: the fix is a
single boolean-representation decision in legacy lowering, a front-end change on a route
scheduled for retirement, and repairing legacy front-end holes is explicitly not this
program's goal (14.11).

Test evidence, as run: `cargo test --test ao_arena_schedule_cast_contract` = 6 passed, 2
ignored; with `-- --ignored`, the arena self-host cell passes and the legacy pin fails at
the build (`Some(1)` vs `Some(0)`), which is the pinned fact. The stage-3 regression set
re-run on the final binary: `detector_nll` 10, `ao_projected_copy_field` 4,
`ao_main_wrapper_arity_01` 3, `ao_extern_return_type_unknown_01` 2,
`ao_mir_borrow_region` 5 (+1 ignored), `ao_arena_ref_annotation` 7 (+2 ignored),
`codegen_field_string_owner` 4, `sh_uni02_decision_source` 7 (+3 ignored),
`b6_arena_gate_report` 3, `arena_loop_scope_drop` 12, `arena_nll_borrow_conflict` 3,
`arena_nll_original_mir_immutability` 2, `arena_nll_partial_drop_coverage` 3,
`b1_drop_uninit_probe` 2, `cli_1b_f_move2_drop_insertion` 3,
`cli_drop_loss_injection` 2, `cli_drop_partial_move_multi_field` 5,
`cli_ownership_loop_cells` 5 — all green.

### 14.15 Revised closure review of stage 3 — solid, and not done

Solid, with a named witness for each:

1. Every stage-3 repair above is on a route the corpus uses, not on a side branch (E2).
2. The two region repairs (14.3, 14.4) removed a *false refusal* at two sites and kept a
   negative control at each site, so precision was not bought with silence (E3).
3. The entry-wrapper repair and the extern-return repair each restored a capability
   without loosening a rule (E3).
4. The schedule repair (14.12) is a *placement* fix on the single scheduler both routes
   use, with both wrong alternatives measured (144 `R3` and 17 `MISSING-DROP`) before it
   was chosen; the probe now validates the shipped schedule at the same point legacy does.
5. The two scheduler repairs (14.13) narrow "what counts as a definition" and "where the
   destruction site goes"; each has a positive witness that runs and a neighbouring
   negative control, and both were measured on the self-host program first.
6. The cast repair (14.14) removes an illegal instruction class at both return sites;
   G2 is byte-identical (verdicts did not move), and every G3 change is a program moving
   from failure to `CLEAN-RUN`, never a pinned failure being re-labelled.

Not done, stated plainly:

* `compiler/combined.sha` remains the one G3 `MISMATCH`, and the failing side is now the
  **legacy** route (`AO-LEGACY-BOOL-MIXED-WIDTH-01`, pinned, not repaired).
* `AO-ARENA-CONST-INT-TYPE-01` — the constant emitter still ignores the arena TypeId;
  the return site compensates, the class is not retired. Related to #55.
* `AO-ARENA-IFLET-SILENT-DROP-01` (#77) — still the clearest *silent* execution defect
  known; untouched by this stage.
* `AO-PRINT-I1-ABI-01` (#55) — a boolean handed as `i1` to a `void(i64)` callee on both
  paths; no ownership instrument sees it.
* `AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01` (#96) — filed, witness only.
* Legacy holes #104, #105, #98 and now `AO-LEGACY-BOOL-MIXED-WIDTH-01` — measured,
  pinned, not repaired.
* The two site-level region rules remain a contract kept by two implementations, not a
  shared function; §12.9's placement decision is still the structural fix (stage 5).
* Stage 3 is **not** a ratification. Arena stays unratified until stages 4–7; a clean
  self-host build is evidence, not a ratification, and the items above are the reasons.
