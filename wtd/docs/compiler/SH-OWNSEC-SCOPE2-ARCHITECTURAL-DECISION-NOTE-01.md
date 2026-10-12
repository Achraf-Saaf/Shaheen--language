# SH-OWNSEC SCOPE 2 — ARCHITECTURAL DECISION NOTE 01
## Full-Program Equivalence Adjudication of the `ownsec_10` ↔ `v04` Conflict

**Note ID:** SH-OWNSEC-SCOPE2-ARCHITECTURAL-DECISION-NOTE-01
**Companion artifacts (NOT modified in this phase):**
- `wtd/docs/compiler/SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01.md`
- `wtd/docs/compiler/SH-OWNSEC-SCOPE2-REVIEW-ADDENDUM-01.md`

**Authority:** Architectural lead — *TEAM 2 — ARCHITECTURAL DECISION GATE: Scope 2 / Full-Program Equivalence*
**Phase:** Read-only adjudication + decision-note amendment only
**Implementation:** **NOT AUTHORIZED**
**Mode:** READ-ONLY. No source, test, fixture, spec, frozen contract, or existing artifact modified; no build, test, probe, or executable run; no staging/commit/branch/remote/GitHub write.
**Date:** 2026-10-11

---

## A. Complete-program comparison (not just loop bodies)

### A.0 Reproduction of the complete sources (evidence-exact)

**`ownsec_10` — in-tree fixture.** `wtd/tests/sh_ownsec_01_adversarial.rs:210` (test `ownsec_10_move_in_loop_body_rejected`, `:204-212`):

```shahin
دالة main() -> عدد { متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }
```

**`v04` — external retained artifact.** `C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\validation_p0\v04_bounded_break.sha`
(**141 bytes; untracked, ephemeral, external to the repository** — the complete source is available as recorded in contract §6):

```shahin
دالة main() -> عدد { متغير س = "نص"; متغير ت = 0; طالما (ت < 2) { متغير ص = س; اكسر } ارجع 0 }
```

**Availability limitation (stated, not reconstructed).** `v04` does **not** exist in the tracked tree; its
source was read **byte-exactly** from the external retained artifact above. It was **not** reconstructed from IR
or prior descriptions. `ownsec_10` is fully in-tree.

### A.1 Complete op-by-op trace (every relevant operation)

| Phase | `ownsec_10` | `v04` |
|---|---|---|
| **Before loop** | `متغير س = "نص"` — **init** of root local `س` (non-Copy string, owns heap) | `متغير س = "نص"` — **init** of `س`; then `متغير ت = 0` — **init** of `ت` (Copy `عدد`) |
| **Loop header `H`** | `طالما (1 == 1)` — condition constant-true | `طالما (ت < 2)` — condition true at first check (`ت = 0`); `ت` is **not** modified anywhere |
| **Loop body (first/only pass)** | `متغير ص = س` → **MOVE `M`** of `س`; `اكسر` → **BREAK** (leaves `L`) | identical: `متغير ص = س` → **MOVE `M`**; `اكسر` → **BREAK** |
| **Back-edge** | **never taken** — `BREAK` transfers to the exit block | **never taken** — same |
| **After loop** | `ارجع 0` — `س` and `ص` **not read** | `ارجع 0` — `س`, `ص`, `ت` **not read** |

### A.2 Moved place/root and every later use

- **Moved place/root:** the root local **`س`** (non-Copy), moved by `M` in the loop body. `ص` is a fresh
  binding that receives ownership.
- **Later read / move / borrow / reinitialization of `س`:** **none** in either program (no post-loop use, no
  second move, no borrow). **Reinitialization is not required** because the back-edge that would re-execute `M`
  is never reached.
- **Later use of `ص`:** **none** in either program.

### A.3 Post-loop state and whether it independently justifies rejection

| Post-loop state | `ownsec_10` | `v04` |
|---|---|---|
| `س` | moved | moved |
| `ص` | owns the value moved out of `س` | owns the value moved out of `س` |
| `ت` | (does not exist) | `0` (Copy, live, unused) |

- The **only** post-loop textual difference is `v04`'s extra live **Copy** local `ت` — **no ownership effect**
  (Copy values are outside INV-MEM-05; contract A4).
- The only post-loop ownership events are **scope-exit drops** of `س` (moved-from) and `ص` (owner). Any
  aliased-drop double-free was the **Scope 6** finding — **CLOSED/RECONCILED**; `v04` runs clean post-S6
  (`SH-OWNSEC-S6-CLOSURE-REVIEW-01.md:163`; contract §6, lines 216-231). This is **not** a Scope 2 move/use
  violation.
- **Conclusion:** the post-loop state does **not** differ in any way that independently justifies rejection.
  There is **no** post-loop read, move, or borrow in either program.

### A.4 The three equivalence questions (kept distinct)

1. **Loop-body equivalence:** **YES** — the bodies are identical (`متغير ص = س; اكسر`); the `اكسر` is
   unconditional and dominates the back-edge, so the body executes once.
2. **Complete-program ownership equivalence:** **YES** — identical move/use/reinit structure (§A.1-A.3); no
   post-loop use; no reinit needed; the only differences are the header condition expression and an extra
   unused Copy local, neither of which engages any ownership invariant.
3. **Test-harness outcome equivalence:** **NOT DIRECTLY COMPARABLE** — `ownsec_10` is executed by the
   in-process harness `audit_probe` (retained result: **no diagnostic** ⇒ `ACCEPT_INVALID`); `v04` is **not in
   the test suite at all** (only a driver-level record). The harness never produces a `v04` outcome, so there is
   no common harness measurement; the comparison is between a **test expectation** and an **established
   disposition**.

---

## B. What the test actually proves (exact diagnostics)

### B.1 Harness behavior (evidence)

- `audit_probe` (`wtd/tests/sh_ownsec_01_adversarial.rs:32-74`) runs **in-process**
  lexer → parser → normalizer → `convert_program` → `SemanticArena` → `OwnershipPass` → `ArenaToMir`, and
  returns `(names, errs.is_empty(), errs)` where `errs` = `ArenaToMir::generate_mir` errors **+**
  `sema.diagnostics` messages (`:65-67`) **+** `ownership.diagnostics()` messages (`:68-70`). It does **not**
  call the driver (`src/main.rs`), compute an exit code, or emit an executable.
- `assert_rejected` (`:99-110`) passes iff `errs` is non-empty (`Ok((_, false, _))`) **or** parsing failed
  (`Err(_)`); it panics `ACCEPT_INVALID` iff `errs` is empty and parsing succeeded.
- **Retained result for `ownsec_10`:** `ACCEPT_INVALID` (`SH-AUDIT-OWNSEC-02-evidence-triage.md`: ownsec_10
  FAIL; §3.1/§3.3/§3.4). Therefore `errs` was **empty**.

### B.2 Strict separation of claims

| Claim | What `ownsec_10`'s run actually establishes |
|---|---|
| **any diagnostic** | **NONE** — `errs` empty. |
| **an ownership diagnostic** | **NONE** — `OwnershipPass.diagnostics()` empty. |
| **the intended use-after-move condition** | **NOT produced** — no `UseAfterMove` (nor any) diagnostic exists. |
| **driver-level compilation failure** | **NOT exercised** — the harness never drives `main.rs`; no exit code is produced. |
| **MIR/executable suppression** | **NOT exercised / NOT proven** — `ArenaToMir::generate_mir` *ran* and returned no errors; no executable is created by the harness at all. |

**Therefore the test proves only an in-process arena-pipeline diagnostic-*presence* outcome; it does **not**
prove a driver verdict, an exit code, or MIR/executable suppression.** For `ownsec_10` the exact diagnostic is
**none** — i.e., the rejection the test asserts was **not detected at all**. (This is exactly why the directive
warns not to treat "an arbitrary Arena diagnostic" as proof of the intended rejection: here there is **no**
diagnostic.)

---

## C. Re-adjudicated classification

### **B — Real contract conflict** (retained, now on a **complete-program** basis).

**Why B.** The **complete-program ownership semantics** of `ownsec_10` and `v04` are **equivalent** (§A: same
one-time non-Copy move of root `س`, no later read/move/borrow, no reinit required, no post-loop ownership
difference that justifies rejection), **yet their required outcomes differ**: `ownsec_10`'s test requires
**REJECT**, while `v04`'s established disposition is **ACCEPT** (contract §6; plan §2.2; S6 closure). Equivalent
complete-program semantics + genuinely differing required outcomes ⇒ **B**.

**Why not A (false conflict).** A requires a *relevant control-flow or post-loop ownership difference* that
explains the outcomes. There is none: the body is identical and unconditional-`اكسر`-dominated, the header
condition cannot change iteration count, and there is **no post-loop read/move/borrow** in either program. A
difference that cannot explain the reject expectation is not an A justification.

**Why not C (insufficient evidence).** Equivalence **is** establishable: `ownsec_10` is fully in-tree; `v04`'s
complete source is read byte-exactly from its retained artifact; `v04`'s single-iteration control flow is
corroborated by retained IR (`…\validation_p0\c2_break_arena.log:498-554,658-714` — body block branches to the
exit block, **no back-edge**); and the Legacy verdicts are retained (`…\ownsec02\legacy_break.txt` has no
`E40001` ⇒ accept; `legacy_bounded.txt:73` has `E40001` ⇒ reject the *repeatable* case). The `v04` in-tree
absence is a **stated limitation** (input availability), not a failure of equivalence evidence.

**Consequence.** The conflict is between an **artifact-level test expectation** and the **established
disposition + the ratified rule**; it is **not** a conflict with a frozen contract, and the rule is **not**
changed here.

---

## D. Contract decision boundary — C1 / C2 / C3 (definitions cited)

### D.1 Exact definitions (read from source, quoted verbatim)

From the **FROZEN** `spec/04_ownership.md §9.1` (`:300-307`):

| Class | Description | Approval |
|---|---|---|
| **C1 — Clarification** | Non-semantic (wording, examples, typos) | Doc-only, no ADR |
| **C2 — Bug Fix** | Aligns behavior with this contract | Bug report + regression test |
| **C3 — Semantic Change** | Alters move/borrow/lifetime behavior | ADR + RFC + certification re-run |
| **C4 — Breaking Change** | Removes/alters a frozen guarantee | ADR + RFC + major version bump + certification re-run |

`spec/04_ownership.md §9.2` (`:309-317`) gives the C3/C4 procedure (ADR in `docs/compiler/decisions/` →
engineering review against invariants → regression test → certification re-run (`certs/`) → maintainer approval
→ version bump → update contract + `MEMORY_MODEL.md`). `§9.3` (`:319-323`) states the guardrails ("No silent
changes"; "Any ownership bug found after freeze → certification failure → must be fixed or explicitly waived via
C4"). The Scope 2 contract references these classes at §9.2 item 2 (lines 320-322) and §11.2 (lines 355-361)
and **does not redefine them**.

### D.2 Recommendation: **C2 — Bug Fix.**

**Argument (from the definitions, not the labels):**

- **C1 does not fit:** the rule changes detectable accept/reject behavior for the repeatable case; it is not
  wording/examples/typos.
- **C3 does not fit for the `v01`/`v02` alignment:** the frozen contract already states **INV-MEM-05 (No
  Use-After-Move)** as a property of *executing* the program (`spec/04_ownership.md:28,335`). A repeatable loop
  re-move without re-initialization **is** a use-after-move on the second iteration. Enforcing rejection
  therefore **aligns behavior with the contract** — the exact C2 description. Corroboration: the **Legacy path
  already rejects `v01`/`v02` with `E40001`** (triage §3.3 L1/L2; retained `legacy_bounded.txt:73`), and
  `spec/04_ownership.md §11` lists `src/ownership_pass.rs` among the passes that enforce this contract — so the
  Arena path's acceptance is its **non-conformance**, not the contract's silence.
- **C4 does not fit:** no frozen guarantee is removed or altered.
- **C2 approval required:** a **bug report** (GAP-01) **+ a regression test**, i.e. the S2 corpus fixtures
  (contract §7 E9-E13) — **not** an ADR and **not** a frozen-spec change.

**Where the policy belongs (recommendation):** in the **existing Scope 2 ownership contract** (already recorded
there) enforced by a regression test; **no ADR and no frozen-specification change** are required under C2. The
*enforcement mechanism* (making the Arena path fatal vs. the Gate) is **out of scope** here — it is **Scope 1 /
the frozen gate contract** (contract §8, §9.1, §11.3).

### D.3 C3 fallback (if the architect reads the loop-silence differently)

If the architect determines that the frozen spec's silence on loops means loop back-edge semantics are
**unspecified** (so adding a rule is a **semantic change** rather than a bug fix), then the classification is
**C3**, and the **`spec/04_ownership.md §9.2` procedure applies in full**: propose an **ADR** in
`docs/compiler/decisions/`, engineering review against the invariants, add a regression test, **re-run the full
certification suite (`certs/`)**, obtain maintainer approval, and bump the LS minor version. This is a policy
question for architectural authority; **it is not decided or bypassed here.** (`§9.3` "No silent changes"
requires that whichever class is chosen be recorded with its approval artifact.)

---

## E. Approved policy direction vs. decisions still blocked

**Policy direction recorded (a direction only — NOT implementation authorization):**

1. A move is **not** rejected merely because it is inside a loop.
2. **Reject** when a reachable control-flow path performs an invalid subsequent use or a repeated move without
   valid re-initialization.
3. **Accept** a single-execution break case when no independent ownership violation exists (A2).
4. Do **not** treat an arbitrary Arena diagnostic as proof of the intended ownership rejection.

**Still blocked (require architectural/implementation authority):**

1. **`ownsec_10` re-ratification** — a test-artifact change (see §F).
2. **Final C1/C2/C3 ratification** — this note recommends **C2**; the architect decides (§D).
3. **Enforcement mechanism / authority boundary** — OwnershipPass vs. Gate; **Scope 1**.
4. **CFG/back-edge/dominator analysis mechanism** — required for R2/A2/A3; contract §9.2 item 1.
5. **Missing fixtures/probes** — nested loops, `اكمل` (continue), reinit, unbounded; contract §7 E9-E13.
6. **"Single-execution" static predicate** — a sound A2 predicate for all loop forms (contract §9.2 item 5).

---

## F. Disposition of `ownsec_10`

- **Rule-level disposition (determined by this adjudication):** **ACCEPT (A2)** — `ownsec_10` is the **same
  single-iteration class as `v04`** (equivalent complete-program ownership semantics, §A), so under the
  recorded policy direction (§E.3) and the contract's A2 the correct disposition is **accept**.
- **Test-artifact disposition:** **OPEN / undecided** — the in-tree test asserts reject and **cannot be
  changed in this phase** (no test/source modification is authorized). Re-ratifying it (converting the negative
  control into a documented-accept case) is part of a **separate implementation authorization**, per contract
  §6/§9.2 item 6.
- Therefore: **rule-level accept; test-artifact change blocked.**

---

## G. No-change statement

- No source, test, fixture, specification, frozen contract, Scope 2 contract, or addendum was modified.
- No build, test, probe, or executable run was performed.
- No Git mutation (no stage/commit/stash/reset/clean/restore/rebase; no remote/branch/HEAD/ref change) and no
  GitHub write occurred. All dirty/untracked work is preserved.
- The **only** file created by this phase is this decision note. **No implementation and no test outcome was
  changed.**

**Evidence limitation explicitly stated:** `v04` is absent from the tracked tree (source read from the external
retained artifact); no dedicated retained arena CFG/MIR dump exists for `ownsec_10` (its CFG is inferred from
the identical body plus `v04`'s retained IR); no driver-level E2E artifact exists for `ownsec_10`; `E40001` is
the rendered `MIR_INVALID_BLOCK` code (dynamic), not a source literal.

---

## Terminal state

**`FULL-PROGRAM EQUIVALENCE ADJUDICATED OR EVIDENCE GAP EXPLICIT / POLICY DIRECTION RECORDED / IMPLEMENTATION NOT AUTHORIZED / STOP`**

*Stop here. Awaiting architectural review. No implementation, test outcome, rule, or artifact was changed.*
