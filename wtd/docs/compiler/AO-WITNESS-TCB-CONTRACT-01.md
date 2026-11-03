# AO-WITNESS-TCB-CONTRACT-01 -- witness admissibility, TCB boundary,
# and independent-oracle contract (APPROVED CONTRACT)

**Date:** 2026-10-23.
**Status:** APPROVED -- D-1..D-6 ruled by the owner on 2026-10-23, with the
standing conditions recorded in section 12. This document itself changes no
source, test, gate, contract or specification file. No Git operation is
performed.
**Authority:** owner ruling of 2026-10-23 (planning order fixed: witness
contract + TCB first, then independent oracle, then AI guardian).
**Inputs adopted:** `AO-B1A-NEXT-OBS-ARCH-REVIEW-01.md` (F-1/F-2/F-3,
B-1..B-8, C-1..C-6), `AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01.md`,
`AO-B1A-NEXT-OBS-CB7-CLOSURE-01.md`, and the frozen gate contracts named in
`src/ownership_gate.rs:1-5`.
**Non-goals:** changing the gate, changing `Accept`/`Reject`/`Unavailable`,
changing the `Unavailable` cap, changing verdict precedence, changing any
diagnostic or obligation format, adding syntax, or admitting AI into the
per-compilation path.

---

## 1. The gap this contract closes

Today a gate obligation carries a status:

```
[GATE-OBL] code=OGA-DROP name=drop correctness status=Satisfied reason=...
```

`Satisfied` is produced by a detector and justified by prose in `reason`. It is
not a certificate. Nothing in the artifact lets an independent reviewer take
the claim, re-run a check on it, and get the same answer -- the reviewer has to
trust the detector's code path end to end.

That is exactly the situation the owner's acceptance rule forbids: *every
Satisfied obligation must have a valid witness tied to the obligation and to
the semantic context, and a missing or corrupted witness must never become
Satisfied.*

The contract therefore does three things:

1. defines what a witness **is** (a typed, canonical, checkable artifact, not a
   text blob and not a model output);
2. defines the **TCB**: the exact set of code whose correctness a verdict
   depends on, per witness kind;
3. defines **independence** for the second key, in a way that cannot be
   satisfied by "a second tool that repeats the same mistake".

It changes no verdict. It defines the mechanism that will later be allowed to
constrain one.

---

## 2. States, precedence, and what may never happen

These are existing facts, quoted so that this contract cannot drift from them.

`src/ownership_gate.rs:412-423`:

```
enum GateVerdict { Accept, Reject, Unavailable }
```

`src/ownership_gate.rs:1169-1187`:

```
Failed  (> any)   -> Reject
Unavailable       -> Unavailable
all Satisfied     -> Accept
```

`src/ownership_gate.rs:1191-1204`: `--force` never rewrites the verdict; it
changes only the pipeline action and preserves the original verdict behind
`ACCEPT-BY-FORCE` / `CONTINUE-BY-FORCE`.

The contract adds invariants; it does not add a fourth state and does not
reorder precedence.

| id | invariant |
|---|---|
| **INV-W1** | An obligation is `Satisfied` only if every declared sub-claim of that obligation is discharged by at least one admissible witness that passes its checker and is not vetoed by the oracle. |
| **INV-W2** | Absence of a witness is **never** evidence of safety. A missing witness yields `Unavailable` (reason-coded), never `Satisfied`. |
| **INV-W3** | A corrupted, unparsable, mis-bound, or failed witness is rejected. If it was the only support for a sub-claim, the sub-claim is `Unavailable` -- a malformed witness is an evidence gap, not counter-evidence, and never a pass. |
| **INV-W4** | The checker never reads `producer.class`. A witness with byte-identical payload is judged identically whether a kernel pass or a model proposed it. |
| **INV-W5** | `--force` is outside the witness lattice. It cannot create, repair, or substitute a witness; a forced run carries the same obligation statuses as an unforced run. |
| **INV-W6** | Determinism: same input artifact bytes + same witness bytes + same TCB digests => same status and same reason code. No timestamps, no floats, no iteration-order dependence in the claim. |

INV-W2 is the rule the owner stated in the ruling: the model's inability to
decide is not a Reject, and its confidence is not an Accept.

---

## 3. The witness model

### 3.1 Obligation registry (the missing structure)

One witness per obligation is not enough: an obligation like `OGA-DROP` makes
several distinct claims (schedule/emission identity, need-drop classification,
exactly-once per path, no missing drop). The contract requires an explicit
**registry**:

```
registry: obligation_code -> [ sub_claim ]
sub_claim {
  id:            stable string, e.g. "OGA-DROP/schedule-emission-1to1"
  statement:     one sentence, checkable
  kinds:         [ witness_kind ]        // admissible
  counter_kinds: [ witness_kind ]        // evidence that DISPROVES it
  context_scope: PROGRAM | TYPE | SOURCE_SPAN
}
```

The seven gate-owned obligations are `OGA-PROV`, `OGA-UAM`, `OGA-MOVE`,
`OGA-BORROW`, `OGA-NLL`, `OGA-DROP`, `OGA-DBLFREE`
(`src/ownership_gate.rs:1149-1167`). The registry must eventually cover all
seven. An obligation with an empty `kinds` list is `Unavailable --
REGISTRY_GAP` by construction; that is a truthful status, not a failure.

**Registry is TCB.** Adding, removing, or weakening a sub-claim is a TCB
change and requires review with a stated reason. It is the single most
dangerous artifact in the design: a registry that quietly omits the hard
sub-claim would make every program Accept while looking rigorous.

### 3.2 Satisfaction rule

For an obligation `O` with sub-claims `c1..cn`:

```
Satisfied(O)  <=>  forall ci. exists w. kind(w) in kinds(ci)
                              and binds(w, ci)
                              and check(w) = PASS
                              and oracle(w) != VETO
Failed(O)     <=>  exists ci. counter_evidence(ci)      // concrete, not absence
otherwise     -->  Unavailable(O) with a reason code
```

This is a per-obligation refinement. The overall verdict then uses the
unchanged `overall_verdict` precedence. Consequence: the contract can only
make `Satisfied` harder, never easier.

### 3.3 Binding and replay protection

A witness must be unusable outside the context it was produced for. Binding is
by digest, never by file name or by convention:

```
context_digest = SHA256( canonical(
    obligation_code, sub_claim_id, function_identity,
    mir_digest, type_table_digest, toolchain_digest, tcb_manifest_digest ))
```

Two binding scopes, declared per sub-claim:

* `PROGRAM` -- the digest includes the whole function/MIR content. The witness
  is valid for exactly this program and this build.
* `TYPE` -- the digest covers the type table and toolchain only, because the
  claim is about a type property (e.g. `need_drop`) and is program-independent.
* `SOURCE_SPAN` -- the digest covers the file digest and the span bytes.

A witness whose `context_digest` does not match the obligation's context is
`CONTEXT_MISMATCH`, never a pass. The digest covers the semantic context and
the version digests that produced it (MIR content, type table, toolchain, TCB
manifest), so a witness is never reusable in another context merely because
the program text is identical: same text under a different compiler or checker
version is a different context.

### 3.4 Canonical form

The payload is serialized deterministically: sorted keys, integers and
lowercase hex only, no floats, no timestamps, no locale-dependent text, ids
carried by value. Two witnesses that make the same claim must serialize to the
same bytes. This is what makes "the same witness" a decidable question and
what lets INV-W6 be testable.

---

## 4. Witness record schema

```
witness {
  schema:      "ao-witness/1"
  kind:        W1 | W2 | W3 | W4 | W5
  claim: {
    obligation:       "OGA-..."
    sub_claim:        "<registry id>"
    subject:          <place | fact-id | span | (type-id, field-path)>
    context_digest:   "<sha256>"
    context_scope:    PROGRAM | TYPE | SOURCE_SPAN
  }
  payload:     <kind-specific, canonical, section 5>
  producer: {
    class:      KERNEL | TOOL | AI_PROPOSAL
    id:         "<name>@<version>"
    build:      "<sha256 of the producer binary>"
  }
  checks: [
    { checker: "<name>@<version>", checker_digest: "<sha256>",
      result: PASS | FAIL, detail_digest: "<sha256>" }
  ]
  oracle: {
    name: "<name>@<version>", oracle_digest: "<sha256>",
    independence: I0 | I1 | I2 | I3 | I4,
    result: PASS | VETO | UNAVAILABLE
  }
  limits:  [ "<sentence>" ]      // mandatory, non-empty
  retired: none | <site ids>     // sub-claims about retired sites
}
```

Rules:

* `producer.class` is recorded for audit and **never read by the checker**
  (INV-W4).
* `limits` must be non-empty. A witness that claims more than its kind can
  prove is malformed (INV-W3).
* `checks` and `oracle` are carried inside the witness so the artifact is
  self-describing; they are re-computed, never trusted as given.
* A witness with `kind: W5` cannot be admitted today (section 5.5).

---

## 5. Witness kinds

A kind exists only if a **checker** exists. A claim whose only admissible kind
has no checker is `Unavailable -- NO_CHECKER`. This is how the measured
blockers B-2/B-3/B-4 become structural facts of the schema instead of policy
promises.

### 5.1 W1 -- PLACE_LIFECYCLE (OGA-DROP, OGA-DBLFREE)

**Claim shape.** For a place `P` (local + projection) and each structurally
reachable path class of the function: `P` is initialized at most once, dropped
at most once, and if `P` needs a drop and is initialized, exactly one drop
reaches it.

**Payload.** Function identity; `P`; the per-path-class list of
(init sites, drop site ids, record ids); the retired-site set.

**Checker (exists in substance, not in this form).**
`collect_emitted_drops` (`src/ownership_gate.rs:1045-1059`) gives every emitted
`Drop` its stable `DropId` and shipping `(block, statement)`; the DBLFREE state
machine keys records by `DropId` and skips retired sites
(`src/ownership_gate.rs:1593-1605`); the exactly-once fixpoint runs over
`MirCfg` from `src/ownership_gate.rs:1576` onward. Those are the pieces; the
work is to expose them as a total function over a canonical payload.

**TCB members.** `MirCfg` construction; `effective_record_location`; the
`need_drop` classifier; the schedule-commit invariant
(`MirDropRecord` commit, `src/mir.rs:963`); the retirement ledger
(`src/mir.rs:364-396`).

**Oracle (>= I3, not yet built).** The emitted IR text is a different
representation of the same lowering: for each scheduled drop site it should
contain a null-guarded free call plus a null store. The oracle parses the IR,
counts distinct free sites per subject, and compares with the scheduled site
set. It is a *lowering-correspondence* check, **not** an execution check: per
B-3 the null guard means the IR cannot tell which branch runs.

**Limits (mandatory in every W1 witness).** Nothing here observes execution;
a scheduled drop may execute as a no-op; exactly-once is static.

**Availability today.** Checker: mechanism exists. Oracle: not automated.
Serde/payload: does not exist. => W1 is not admissible yet under the two-key
rule; Phase 0 only.

### 5.2 W2 -- SPAN_FACT (OGA-PROV, OGA-BORROW source facts)

**Claim shape.** A source-written fact at a resolved span: "at span S, the
borrow/move described by K exists with subject X".

**Payload.** File digest; byte-range span; fact kind; subject; carrier fact id
(when one exists).

**Checker.** Span resolution to the syntactic node plus the carrier-subset
rule already used by AO-G4: the emitted fact set must be a subset of the
carrier's (`OGA-BORROW-FALSE-PROMISE` is the existing failure mode when it is
not).

**Concrete Unavailable case (already measured).** G3, implicit `&self`
receivers, has no AST span. A sub-claim that needs that span is
`Unavailable -- NO_ANCHOR`, and it must stay so; this contract does not invent
an anchor.

**Oracle (>= I3).** Re-parse the source text with an independent path and
re-derive the fact at the span; compare with the witness payload. The carrier
enumeration is a second, separately-produced artifact.

**Limits.** W2 proves a *source-level* fact; it never proves the fact holds at
runtime.

### 5.3 W3 -- CARRIER_SERVED (OGA-MOVE, OGA-BORROW canonical facts)

**Claim shape.** Every indexed canonical fact is served by at least one
carrier record, and every service relationship is identified by
`(fact id, record id)`.

**Payload.** The mapping list; counts on both sides.

**Checker.** The existing coverage/identity audit: facts must be a strict
subset of carrier records, and each fact must have a serving record. The
failure mode is already named in the tree (`OGA-MOVE-FALSE-MOVE`,
`OGA-MOVE-FALSE-COPY`, `OGA-BORROW-FALSE-RECORD`, `...-FALSE-PROMISE`,
`...-FALSE-IDENTITY`).

**Oracle (>= I3).** Enumerate carrier records independently from the shipping
MIR artifact (`--dump-gate-records`, now phase-labelled by C-B7-b) or from the
pre-optimize dump, and diff the two enumerations. Two artifacts, two code
paths, same producer.

**Limits.** Coverage of the *carrier* is not coverage of the language: a fact
that was never minted cannot be found missing by this witness.

### 5.4 W4 -- TYPE_PROPERTY (need_drop, field ownership)

**Claim shape.** A property of a type or field: "type T, field path F, needs a
drop" (or owns its payload, etc.).

**Payload.** Type id; field path; property; the type-table source of truth.

**Checker.** Type-table lookup plus internal consistency.

**Oracle (>= I3).** The codegen layout (struct emission / GEP chain) is an
independent statement of the same property; a mismatch is a veto.

**Limits.** W4 is program-independent; it says nothing about whether a
particular place was initialized.

### 5.5 W5 -- RUNTIME_EVENT (RESERVED, NO CHECKER, TICKETS ONLY)

**Claim shape (reserved).** "At run R, sequence N, event E (Move | Drop |
Dealloc) occurred for allocation id A at site S."

**Status: not admissible.** No checker exists, and the three measured blockers
bound what any future checker could prove:

* **B-2** -- the tracker observes only tracked allocations: `shahin_malloc` /
  `shahin_strdup` payloads and array data. `shahin_dict_free`, region frees,
  array headers, dict entries and the tracker's own nodes are outside the
  channel (`src/qamar/runtime.c`; audit in the arch review F-2).
* **B-3** -- every drop compiles to a null-checked free plus a null store
  (`src/mir_to_ir.rs:3049-3139, 2674-2732`). A prevented double free and a
  single free produce the same trace: the guard masks the population.
* **B-4** -- a move is a plain store, not a call (`src/mir_to_ir.rs:3180-3214`).
  There is no runtime move event.

Therefore, until B-2/B-3/B-4 are separately resolved: **any sub-claim whose
only admissible kind is W5 is `Unavailable` by construction**, and AI
contributions about runtime behaviour are tickets, never witnesses.

---

## 6. The TCB

### 6.1 Definition

The TCB is the set of components whose incorrect behaviour can turn a
non-Satisfied sub-claim into Satisfied, or vice versa, without any other
component detecting it. Anything that can only *veto* is not in the granting
TCB (it is in the auditing path).

### 6.2 Register

| # | TCB member | why it is trusted | current assurance | known gap |
|---|---|---|---|---|
| T1 | obligation registry (3.1) | decides what counts as proof | none (new) | no completeness check across the 7 obligations |
| T2 | witness parser + canonicalizer | a lenient parser can accept a different claim than it checks | none (new) | must be total and strict; fuzzing required |
| T3 | context-digest function (3.3) | binds a witness to the right subject | none (new) | scheme not implemented |
| T4 | checker W1 (schedule 1:1 + exactly-once) | core drop/double-free evidence | code exists in the gate; not callable as a pure function | extraction work |
| T5 | checker W2 (span + carrier subset) | source-fact evidence | AO-G4 semantics implemented | no independent span resolver |
| T6 | checker W3 (fact -> record coverage) | move/borrow evidence | implemented in the gate | shares code with the producer of the facts |
| T7 | checker W4 (type table) | type-property evidence | implemented | table is single-sourced |
| T8 | retirement ledger | retired sites must not count as live | implemented (`mir.rs:364-396`); gate skips retired (`ownership_gate.rs:1599-1603`) | **E-B7-1**: no live `retired=Some` site was ever observed |
| T9 | verdict lattice | precedence and cap | implemented, unchanged (`ownership_gate.rs:1169-1187`) | none known |
| T10 | TCB manifest + digest | pins which checker version judged a claim | none (new) | must be part of `context_digest` |

### 6.3 TCB rules

* **T-AI-EXCLUDED.** No TCB member may call a model, a network service, or the
  AI guardian. This is mechanically checkable: the witness path must not link
  the model client, and a test asserts the checker entry points are pure.
* **T-PURE.** Checkers are total functions `payload -> PASS|FAIL` with no I/O,
  no clock, no randomness, no global state.
* **T-PINNED.** A verdict records the digests of T1..T10 under which it was
  produced. A witness checked under a different checker version is not the
  same witness.
* **T-MINIMAL-PARSER.** T2 is deliberately small. A rich format is a liability
  here: every optional field is a place where producer intent and checker
  reading can diverge.
* **T-CHANGE-CONTROL.** Any change to T1..T3 or T10 requires an explicit
  review record and a corpus re-measurement. Changes to T4..T8 additionally
  require the oracle's mutation harness to still pass (section 7).

### 6.4 Explicitly outside the TCB

The model and its runtime; the network; the operating system; the allocator;
the LLVM backend (for static claims -- a static claim is about MIR/IR, not
about emitted machine code); the evidence artifacts as *given* (they are
re-derived, not trusted); and `--force`.

---

## 7. The independent oracle

### 7.1 Independence levels

| level | meaning | admissible as second key |
|---|---|---|
| I0 | same function, same data | no |
| I1 | different function, same data, same algorithm | no |
| I2 | different algorithm, same representation (same MIR) | no |
| I3 | different representation (MIR vs emitted IR vs source text), same producer | **yes, minimum** |
| I4 | different producer (runtime trace, external checker) | yes, strongest -- unavailable today |

The owner's requirement -- "not merely a second tool, but one that does not
repeat the same error" -- is exactly the I3 threshold: a second analyzer over
the same MIR can share the same misunderstanding of the MIR. A different
representation cannot share it silently, and when it does disagree, the
disagreement is visible.

### 7.2 Asymmetry: veto only

The gate contract says the gate "never consults an oracle for the verdict"
(`src/ownership_gate.rs:11`). The oracle therefore cannot grant:

```
oracle PASS    -> no effect on the status
oracle VETO    -> the witness is rejected; the sub-claim becomes Unavailable
oracle UNAVAIL -> the witness is not admitted (two-key rule not met)
```

An evidence-backed VETO must be bound to the same claim and context as the
witness it contradicts; a VETO that cannot be bound is not a VETO. And
`oracle UNAVAILABLE` is **not counter-evidence**: it never produces `Failed`,
it withholds admission (the sub-claim stays `Unavailable`, reason
`NO_ORACLE`). Inability to run the oracle and a demonstrated contradiction are
different facts and must never collapse into one another.

This keeps the lattice monotone and prevents the oracle from becoming a second
authority. It also means an oracle bug can only cost Accepts (visible, safe),
never create one (invisible, unsafe).

### 7.3 Mutation requirement

Every oracle ships with a seeded-fault harness: known-bad inputs must be
vetoed. Minimum set per kind:

* W1: delete a scheduled drop; duplicate a drop site; drop a place that needs
  a drop on one path; retire a live site. Each must be caught.
* W2: shift a span by one token; bind the fact to the wrong subject; emit a
  fact absent from the carrier.
* W3: remove one record; duplicate a record; re-point a fact id.
* W4: flip one `need_drop` bit; swap two field offsets.

An oracle that cannot fail its own mutation suite is not an oracle, and the
kind it supports is not admissible. This is the operational answer to "a second
tool that repeats the same mistake": the mistake is made reproducible.

### 7.4 Sampling

Sampling is allowed only where the oracle is expensive, and the rule is fixed
in advance (population, rate, seed) and recorded in the witness. Adaptive
sampling chosen by the producer -- human or model -- is not admissible: it lets
the producer avoid the cases the oracle would catch.

---

## 8. Adoption plan (no semantic change without measurement)

The contract cannot be switched on in one step: today many `Satisfied`
obligations have no serialized witness, so enforcing INV-W1 immediately would
turn Accepts into Unavailable wholesale -- a semantic change disguised as
rigour. The plan is staged, and each phase has a measurable gate.

### Phase 0 -- shadow (no verdict change)

Emit witness candidates for every sub-claim whose kind already has a checker;
run the checker and the oracle; record the result; **the gate verdict is
unchanged and computed exactly as today.**

Measure:
* coverage: fraction of currently-`Satisfied` sub-claims with a passing witness;
* false-fail rate: checker FAIL on a `Satisfied` claim (each one is a finding);
* oracle divergence rate and direction (VETO on Satisfied = high-severity);
* determinism: re-run the same corpus twice, byte-identical witness logs.

Gate to Phase 1: the coverage number is known, every divergence is explained,
zero unexplained checker failures, and no verdict changed.

### Phase 1 -- enforce per kind

For each kind whose oracle passes its mutation suite, a `Satisfied` sub-claim
requires a passing witness. This *will* reduce Accepts; each newly-Unavailable
obligation is a finding to triage, not a regression to suppress.

Gate to Phase 2: the owner accepts the measured Accept -> Unavailable delta and
the reason-code distribution.

### Phase 2 -- enforce globally

Every `Satisfied` sub-claim requires a witness. Kinds without an oracle
(W5 today) remain `Unavailable` permanently until B-2/B-3/B-4 are resolved by
their own authorization.

No phase changes precedence, the cap, diagnostics, or obligation formats.

---

## 9. Unavailable reason codes (closed vocabulary)

| code | meaning |
|---|---|
| `NO_KIND` | the registry declares no admissible kind for this sub-claim |
| `NO_CHECKER` | the kind exists but its checker is not implemented |
| `NO_ANCHOR` | the claim needs a source anchor that does not exist (G3 case) |
| `NO_ORACLE` | the checker exists but no oracle meets I3 |
| `CONTEXT_MISMATCH` | witness bound to a different context |
| `WITNESS_PARSE_FAIL` | malformed or non-canonical witness |
| `CHECKER_FAIL` | the payload does not discharge the sub-claim |
| `ORACLE_VETO` | independent check contradicts the witness |
| `REGISTRY_GAP` | the obligation is not covered by the registry at all |
| `RETIRED_SITE` | the only evidence is a retired site |
| `ENVIRONMENT_BLOCKED` | the evidence channel cannot run here (B-1/B-5/B-6) |

The vocabulary is closed: adding a code is a TCB change (it changes the
meaning of published statuses). `NO_ANCHOR`, `NO_ORACLE` and
`ENVIRONMENT_BLOCKED` are the honest names for the three gaps this project
already has; they make the gap legible instead of hiding it behind a generic
`Unavailable`.

---

## 10. What the AI may and may not do (typed, ahead of the guardian)

This section exists now -- before the guardian -- because the contract must
define the slot the guardian will occupy, or the guardian will define it by
use.

**May:**
1. propose a witness payload of a kind whose checker **and** oracle exist,
   tagged `producer.class = AI_PROPOSAL`;
2. propose routing (which sub-claim to attempt next), recorded as a routing
   record, never as evidence;
3. file tickets (section 10.1).

**May not:**
1. produce a W5 witness, or any witness for a sub-claim restricted by
   B-2/B-3/B-4 (tickets only);
2. modify T1..T10, the registry, a checker, or a reason-code meaning;
3. appear anywhere in the `Satisfied` computation: no field it controls may be
   read by a checker (INV-W4);
4. use, influence, or model `--force`;
5. supply confidence, probability, or severity as a substitute for a payload.

### 10.1 Tickets

A ticket is the only admissible output in the region where no checker exists:

```
ticket {
  id:          sha256(normalized objection + context)   // stable, dedups
  class:       MOVE | DROP | DEALLOC | BORROW | NLL | TYPE
  context:     { file digest, span or mir location, build digests }
  objection:   <the kernel's reason string>
  proposal:    <optional; free text; never evidence>
  reduced:     yes | no          // is there a reproducible input?
  status:      new | triaged | reproduced | fixed | wontfix
}
```

Rules: a ticket is **not** a defect until `reduced = yes` and a reproducible
input exists; a ticket never moves an obligation status; a cluster of tickets
is a candidate for a new fixture or a rule change, both of which go through the
deterministic path and the full corpus sweep.

This is the mechanism by which the AI "participates" without entering the
per-compilation path: the kernel writes tickets and validates witnesses; the
model works on tickets offline; its output returns as a witness that the kernel
checks on the next run.

---

## 11. Non-claims

1. This contract does not claim any witness exists today.
2. It does not claim the TCB is small; it claims it is *enumerated* and
   *pinned*.
3. It does not claim an oracle exists; it defines what would count as one and
   how to prove it can fail.
4. It does not turn `Unavailable` into `Reject`, or confidence into `Accept`.
5. It does not authorize any code change, any experiment, or any Git
   operation.
6. A passing witness is evidence **within its stated kind and limits**; it is
   never a proof of runtime memory safety.

---

## 12. Decisions (RULED 2026-10-23)

All six decisions were approved by the owner, with the amendments below. They
are binding on the implementation, not suggestions.

| # | ruling | owner's amendment, recorded verbatim in effect |
|---|---|---|
| **D-1** | **APPROVED** -- explicit per-obligation registry (3.1) | every obligation is decomposed into sub-claims; each sub-claim names its admissible witness kind and its checker; one witness is not enough when the obligation asserts several facts; no obligation is satisfied merely because some witness exists that does not cover all of its sub-claims |
| **D-2** | **APPROVED** -- oracle vetoes, never grants | `oracle PASS` alone proves nothing and grants nothing; a valid VETO bound to the claim blocks acceptance; **a VETO supported by evidence is distinguished from an oracle that could not run -- the latter is not counter-evidence** |
| **D-3** | **APPROVED** -- `PROGRAM` for lifecycle/ownership, `TYPE` for type properties | binding must include the semantic context and the relevant version digests; a witness may not be reused in a different context merely because the code text matches |
| **D-4** | **APPROVED WITH CONDITIONS** -- Phase 0 is the first implementation step | monitoring only: it computes and records the new results but **does not change the current verdict, does not block or allow compilation, and does not change diagnostics or generated code**; non-influence must be **proven by comparing the two paths before success is declared** |
| **D-5** | **APPROVED** -- `Accept -> Unavailable` transitions are measurements | in the shadow phase they are not behavioral regressions, because the actual verdict is unchanged; but they may not be ignored: **each transition is logged with the obligation, the reason, and the missing witness or unavailable checker**; mandatory enforcement does not begin before those cases are reviewed and the transition conditions approved |
| **D-6** | **APPROVED** -- persist per successful compilation | accepted witnesses and their check results are persisted for every successful contract-governed compilation, with the context digest, the versions and the claim reference; on-demand persistence is not accepted because it can lose the evidence needed to reproduce or audit a prior decision; large records may be compressed or stored referentially **without losing recoverability and verifiability** |

### 12.1 Standing conditions (non-negotiable)

1. **No valid witness, no `Satisfied`.**
2. Absence of evidence is never `Failed`; `Unavailable` is used when the
   question cannot be settled, and `Reject` only with counter-evidence under
   the contract.
3. **W5 (runtime events) stays inadmissible** until a checker exists that can
   prove the intended claim, including the B-2/B-3/B-4 observation limits.
4. The shadow is not declared successful merely because it runs: **actual
   verdict stability must be proven**, with the differences measured and
   explained.
5. **Mandatory enforcement starts only after** the oracles pass the per-kind
   mutation tests **and** their real independence is verified.

### 12.2 Order

`Contract -> Shadow Implementation -> Evidence Review -> Approval Gate`.

The contract is this document. The shadow measurement is
`AO-WITNESS-PHASE0-SHADOW-SCOPE-01.md` (scope) and
`AO-WITNESS-PHASE0-EVIDENCE-REVIEW-01.md` (result). Phase 1 is not authorized
by these rulings; it is a separate Approval Gate.
