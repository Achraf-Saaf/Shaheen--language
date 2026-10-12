# SH-OWNSEC SCOPE 2 — REVIEW ADDENDUM 01
## Resolution of the `ownsec_10` ↔ `v04` Contract Conflict

**Addendum ID:** SH-OWNSEC-SCOPE2-REVIEW-ADDENDUM-01
**Companion contract (not modified):** `wtd/docs/compiler/SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01.md`
**Authority:** Architectural lead — *TEAM 2 — ARCHITECTURAL REVIEW DIRECTIVE (Scope 2 / Resolve the ownsec_10–v04 Contract Conflict)*
**Phase:** Read-only evidence review + review addendum only
**Implementation:** **NOT AUTHORIZED**
**Mode:** READ-ONLY. No source, test, fixture, spec, frozen contract, or existing Scope 2 contract was modified; no tests, builds, compiler probes, or executable runs; no Git mutation; no GitHub write.
**Date:** 2026-10-11

---

## 1. Classification

### **B — Real contract conflict.**

**Rationale.** The `ownsec_10` fixture and the `v04` fixture are **semantically equivalent in the relevant
respects** (identical loop body — a non-Copy move immediately followed by an **unconditional** `اكسر`, so the
body executes exactly once and the loop back-edge is never taken). Yet their **required outcomes differ
today**: the `ownsec_10` test requires **REJECT** (`tests/sh_ownsec_01_adversarial.rs:208-211`), while `v04`
has an established **ACCEPT** disposition (plan §2.2 "ناجح"; `SH-OWNSEC-S6-CLOSURE-REVIEW-01.md:163`). Because
the relevant semantics are equivalent but the asserted outcomes differ, this is a real conflict, not a false
one.

**Precise locus of the conflict (important).** The conflict is between an **artifact-level test expectation**
(`ownsec_10`) and an **established fixture disposition + the proposed rule**; it is **not** a conflict with the
frozen language spec (`spec/04_ownership.md` is silent on loop back-edges). Per the directive, the test
expectation is **not** treated as a frozen architectural contract.

**Not A (false conflict).** A would require the fixture to be **non-equivalent** to `v04` with a concrete
control-flow difference. No relevant difference exists (§3, §5): both bodies are `متغير ص = س; اكسر`; the only
textual differences are the loop **condition** (`1 == 1` vs `ت < 2`) and an extra `متغير ت = 0` in `v04`,
neither of which changes iteration count because `اكسر` is unconditional.

**Not C (insufficient evidence).** Equivalence **is** establishable from the available artifacts: the
`ownsec_10` source is in-tree, `v04`'s source is available as an external retained artifact, and `v04`'s
control-flow is corroborated by a retained IR log (§3). The `v04` in-tree absence is a **limitation to state**
(§5, MISSING E-M2), not grounds for C.

---

## 2. Evidence references (exact paths and line ranges)

### 2.1 The `ownsec_10` fixture and its control flow

| Item | Reference |
|---|---|
| Test function + fixture | `wtd/tests/sh_ownsec_01_adversarial.rs:204-212` (test name `ownsec_10_move_in_loop_body_rejected`; fixture string at **:210**) |
| Inline premise/comment | `wtd/tests/sh_ownsec_01_adversarial.rs:206-207` — claims "on the 2nd iteration the value is already moved" |
| Fixture text | `دالة main() -> عدد { متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }` |
| Expected diagnostic | The test asserts only rejection (any diagnostic), via `assert_rejected` — it names **no specific** code |

### 2.2 The test harness (does the assertion prove a compiler diagnostic?)

| Item | Reference | What it proves |
|---|---|---|
| `audit_probe` | `wtd/tests/sh_ownsec_01_adversarial.rs:32-74` | Runs lexer → parser → normalizer → convert → `SemanticArena` → `OwnershipPass` → `ArenaToMir` **in-process**; returns `(names, errs.is_empty(), diagnostics)` where `errs` = `sema.diagnostics` + `ownership.diagnostics` + ArenaToMir errors (`:65-70`). Does **not** call the driver. |
| `assert_rejected` | `wtd/tests/sh_ownsec_01_adversarial.rs:99-110` | Passes if `errs.is_empty()==false` **or** a parse error. It therefore proves only that **some diagnostic string appeared somewhere in the in-process arena pipeline** — **not** a driver verdict, **not** an exit code, **not** the absence of MIR/executable. |
| `assert_accepted` | `wtd/tests/sh_ownsec_01_adversarial.rs:77-96` | Mirror positive control. |
| Retained result | `SH-AUDIT-OWNSEC-02-evidence-triage.md:80-85,112` | `ownsec_10` = **FAIL `ACCEPT_INVALID`** (no diagnostic produced by the arena pipeline). |

### 2.3 The `v04` artifact and its single-iteration evidence

| Item | Reference | Note |
|---|---|---|
| `v04` source | `…\sh_audit_probe\validation_p0\v04_bounded_break.sha` (141 B) | **External, untracked, ephemeral.** Not present in the repository tree. Content: `دالة main() -> عدد { متغير س = "نص"; متغير ت = 0; طالما (ت < 2) { متغير ص = س; اكسر } ارجع 0 }` |
| `ownsec_10` text as a file | `…\sh_audit_probe\ownsec02\repro_break.sha` (122 B) | Same text as the in-tree fixture. |
| v04 control-flow evidence (retained IR) | `…\sh_audit_probe\validation_p0\c2_break_arena.log` lines **498-554** and **658-714** | Shows `block_0` (cond `icmp slt i64 %5, 2`) → `switch … label %block_2 [ i1 1, label %block_1 ]`; `block_1` (body) ends `br label %block_2`; `block_2` = exit. **No edge block_1 → block_0.** |
| v04 disposition (record) | `SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md:66` (C2, "one iteration", ناجح); `SH-OWNSEC-S6-CLOSURE-REVIEW-01.md:163` (post-S6 exit 0) | Established accept + clean run. |
| Legacy verdict (break shape) | `…\sh_audit_probe\ownsec02\legacy_break.txt` | Contains **no** `E40001` ⇒ legacy **ACCEPTS** the break fixture. |
| Legacy verdict (repeatable shape) | `…\sh_audit_probe\ownsec02\legacy_bounded.txt:73` | `[errorE40001] Use of moved value: local 0 …` ⇒ legacy **REJECTS** the repeatable case. |

### 2.4 Arena ownership-flow implementation and legacy comparison path

| Item | Reference |
|---|---|
| Arena `OwnershipPass` loop visit (body walked **once**) | `wtd/src/ownership_pass.rs:561-569` (`visit_while_statement`), `:729-745` (`visit_loop_expression`) |
| Arena `OwnershipPass` move sites | `wtd/src/ownership_pass.rs:772+` (`visit_let_statement`), `:847+` (`visit_identifier`), return note `:1085-1094` |
| Arena driver wiring (advisory) | `wtd/src/main.rs:1403` (`ownership.run`), `:1405` (`if ownership.valid()`), `:1411-1419` (advisory print, **no `exit`**) |
| Arena branch gate | `wtd/src/main.rs:1281` (`if use_arena {`), `:783` (`use_arena` detection) |
| Legacy comparison path (NLL/drop/borrow check) | `wtd/src/ast_to_mir.rs:579-640` (`insert_automatic_drops`, `elaborate_drops`, `mir_type_check`, `validate_nll`, `validate_region_constraints`, `borrow_check`) |
| Legacy fatal gate | `wtd/src/main.rs:2117-2133` (`if session.diagnostics.has_errors()` and `!use_force` → `std::process::exit(1)`) |

### 2.5 The diagnostic path for `E40001` / `UseAfterMove`

| Item | Reference | Finding |
|---|---|---|
| Code formatting | `wtd/src/diagnostic.rs:123-139` | `as_str()` = `format!("{}{:04}", prefix, self.code)`; MIR/SSA/Optimization prefix = **`E4`**. |
| `MIR_INVALID_BLOCK` | `wtd/src/diagnostic.rs:469` | `= ErrorCode::mir(1)` ⇒ renders **`E40001`**. |
| Where it is attached | `wtd/src/ast_to_mir.rs:305-315` (`emit_diagnostic`) | **All** MIR-layer diagnostics (including the legacy "Use of moved value" message) are wrapped with `error_codes::MIR_INVALID_BLOCK`. |
| `OWN_USE_AFTER_MOVE` | `wtd/src/diagnostic.rs:460` | `= ErrorCode::ownership(3)` ⇒ would render **`E30003`** (ownership, `E3`), **not** `E40001`. |

**Consequence.** `E40001` is **not** a dedicated move/ownership code and does **not** appear as a literal in
`src/`; it is the **dynamically formatted** `MIR_INVALID_BLOCK` code (MIR category) carrying a *"Use of moved
value"* message. Reports that call it "the legacy E40001 rule" are labeling a generic MIR-layer code.

---

## 3. Minimal control-flow trace

### 3.1 `ownsec_10` fixture (in-tree; source-level trace)

```
main() -> عدد:
  متغير س = "نص"            ; س owns a non-Copy string
  طالما (1 == 1):           ; header H
      متغير ص = س           ; MOVE M (non-Copy)  — executed on the first (and only) pass
      اكسر                  ; BREAK B — unconditional transfer to after-loop (exit)
  ارجع 0                    ; post-loop: س is NOT used
```

- **Second iteration reachable?** **No** — `اكسر` is unconditional and precedes the back-edge; `B` dominates
  any return to `H`.
- **Can the moved value be used again?** **No** — `س` is not used after `M`; `ص` is bound but never read.
- **Valid re-initialization on every relevant path?** **Vacuous** — there is no returning (back-edge) path on
  which `M` re-executes, so no reinit is required.

### 3.2 `v04` fixture (external; source trace + retained IR)

Source trace is **identical** to §3.1 (same body; condition `ت < 2`; extra `متغير ت = 0`), so the same three
answers hold. Corroborated by the retained IR (`c2_break_arena.log:498-554`, `:658-714`):

```
block_0:                                   ; header H
  %6 = icmp slt i64 %5, 2                  ; ت < 2
  switch i1 %7, label %block_2 [ i1 1, label %block_1 ]
block_1:                                   ; loop body
  ...
  br label %block_2                        ; B -> EXIT, not -> block_0  (no back-edge)
block_2:                                   ; loop exit / break target
  ... (null-guarded @shahin_free sites) ...
```

There is **no** `block_1 → block_0` edge ⇒ the loop body executes exactly once.

### 3.3 Equivalence

Both fixtures compile to a single-pass body with **no back-edge**: the same move `M` executes once, the moved
place is never re-used, and no reinitialization is required. ⇒ **equivalent in the relevant respects** ⇒ §1
classification **B**.

---

## 4. Is `BACK-EDGE-PRECISE` still consistent with the evidence?

**Yes.** Under the contract's §4.2 accept condition **A2** ("single-iteration / back-edge unreachable from
`M`"):

- `ownsec_10` and `v04` are **ACCEPT** cases; the Arena path is **already consistent** (it accepts both:
  `ownsec_10` `ACCEPT_INVALID`, triage `:80-85,112`; `v04` accepted in the retained IR run).
- The legacy path is **also consistent** for this shape (`legacy_break.txt` has no `E40001` ⇒ accept).
- The legacy **REJECT** evidence (`E40001`) pertains to the **repeatable** shapes (`v01` no-break, `v02`
  bounded-increment), which are the true `BACK-EDGE-PRECISE` **R1/R2/R3 REJECT** cases — not the break shapes.

Therefore:

- `BACK-EDGE-PRECISE` **remains consistent** with all retained engine evidence.
- The **outlier** is the `ownsec_10` **test expectation** (REJECT), which is inconsistent with (a) the fixture
  as written (its own comment's "2nd iteration" premise is false for the fixture), (b) both production engines'
  behavior, and (c) `v04`'s established disposition. Resolving that outlier is a **test-contract re-ratification**
  (an architectural decision), **not** a change to the rule.

**Per the directive, the rule is not modified here, `v04` is not reinterpreted, and the test is not treated as a
frozen contract.**

---

## 5. Separation of statements

### 5.1 Observed facts (direct artifacts)
1. `ownsec_10` fixture text and its test/harness code (`sh_ownsec_01_adversarial.rs:32-74, 99-110, 204-212`).
2. The harness asserts only "some in-process arena-pipeline diagnostic exists"; it runs no driver and checks no
   exit/MIR/executable.
3. `v04` source (external artifact) and its retained IR showing **no back-edge** (`c2_break_arena.log`).
4. `legacy_break.txt` contains no `E40001`; `legacy_bounded.txt:73` contains `E40001`.
5. `E40001` renders from `MIR_INVALID_BLOCK` (`diagnostic.rs:131,469`; `ast_to_mir.rs:310`); `OWN_USE_AFTER_MOVE`
   would render `E30003`.
6. Arena `OwnershipPass` is advisory (`main.rs:1411-1419`, no exit); legacy move errors are fatal via
   `main.rs:2117-2133`.
7. `visit_while_statement`/`visit_loop_expression` walk the body **once** (`ownership_pass.rs:561-569, 729-745`).

### 5.2 Evidence-backed semantic conclusions
1. `ownsec_10` and `v04` are **equivalent single-iteration cases**; `اكسر` is unconditional and removes the
   back-edge.
2. **Neither** fixture violates INV-MEM-05 (no re-move, no post-move use, no reinit needed).
3. `BACK-EDGE-PRECISE` is **consistent** with the engine evidence; the `ownsec_10` **test expectation** is the
   outlier.
4. The rule's **true** reject cases are the repeatable shapes (`v01`/`v02`), where legacy rejects (`E40001`)
   and arena currently accepts.
5. `visit_*_statement` walking the body once is an **AST-traversal** property of the pass; it does **not**
   establish runtime single execution. The single-execution fact for these fixtures comes from the **source-level
   `اكسر`** (corroborated by `v04`'s IR), **not** from the visitor.

### 5.3 Unproven hypotheses (must not be treated as fact)
1. The **author's intent** for `ownsec_10` (e.g., that a no-break fixture was intended) — unprovable from
   artifacts; the *as-written* fixture is single-iteration.
2. Whether `1 == 1` is constant-folded anywhere upstream (the retained `v04` IR shows `ت < 2` is **not** folded;
   no `ownsec_10` IR is retained) — the fold question is **moot** for conclusion §5.2.2 because the break
   dominates regardless.
3. Whether a future Arena **hard-reject** (if `BACK-EDGE-PRECISE` R1/R2/R3 is enforced) would suppress MIR and
   executable production — **not implemented**, therefore **unproven**.
4. Whether the decision's classification (C1/C2 vs C3) applies per the frozen-spec §9 procedure — **open**
   (§6).

### 5.4 Missing evidence
- **E-M1:** no in-tree (tracked) fixture for the S2 loop corpus; the `v0x` fixtures live only in the external
  temp probe dir.
- **E-M2:** `v04` is **absent from the tracked repository tree**; its source is available only as an external
  probe file and in prior reports. (Equivalence is therefore established partly from an external artifact.)
- **E-M3:** no retained **arena CFG/MIR dump for `ownsec_10` specifically**; the shared-body CFG evidence comes
  from `v04`'s retained IR.
- **E-M4:** no **driver-level** (non-harness) E2E artifact for `ownsec_10` under a ratified rule, and no
  demonstration that an Arena-path rejection would produce no MIR/executable.
- **E-M5:** no retained artifact for nested loops / `اكمل` (continue) shapes.

---

## 6. Unresolved decisions requiring architectural authority

1. **Re-ratify `ownsec_10`'s expected outcome** to **ACCEPT** (the rule's A2), i.e., convert a negative control
   into a documented-accept case — a **test-contract** decision. It **cannot** be performed in this task (no
   test modification is authorized) and is the prerequisite for any S2 implementation authorization.
2. **Confirm the classification** (B) versus the alternative reading that the conflict is a **test
   mis-specification only**; either way the resolution is the same, but the record differs.
3. **Confirm C1/C2 vs C3** for the `BACK-EDGE-PRECISE` rule against the frozen spec §9 change procedure
   (ADR/RFC/certification re-run if C3).
4. **Authorize the in-tree S2 corpus** (repeatable `v01`/`v02`-class reject fixtures + single-iteration accept
   controls) — a fixture/test decision for the implementation phase.
5. **Authority boundary:** whether the verdict is produced by `OwnershipPass` (advisory path) or the Gate
   (frozen gate contract) remains a **Scope 1** decision; Scope 2 defines only the rule.

---

## 7. No-change statement

- No source, test, fixture, specification, frozen contract, or existing Scope 2 contract was modified.
- No test, build, compiler probe, or executable run was performed.
- No Git mutation (no stage/commit/stash/reset/clean/restore/rebase; no remote/branch/HEAD/ref change) and no
  GitHub write occurred.
- All pre-existing modified and untracked artifacts are preserved. The **only** file created by this task is
  this addendum.

**Evidence that could not be obtained (explicit):** in-tree `v04` source (E-M2); a dedicated retained
`ownsec_10` arena CFG/MIR dump (E-M3); any driver-level E2E artifact for `ownsec_10` (E-M4); nested/continue
probes (E-M5).

---

## Terminal state

**`CONFLICT CLASSIFIED / CONTRACT APPROVAL PENDING ARCHITECTURAL REVIEW / IMPLEMENTATION NOT AUTHORIZED / STOP`**

*Stop here. Awaiting architectural review. No implementation, test outcome, rule, or contract was changed.*
