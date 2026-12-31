# OGA-P1-B — AMENDED CONTRACT (Lead Amendments R2.1/R2.2/R2.3) + LIVE EVIDENCE R0

**Authority: Project Lead — APPROVED WITH AMENDMENTS.** This document is the
binding, frozen contract for the P1-B (BORROW Infrastructure) WP. It overrides
any prior P1-B statement that lacks the amendments below.

## 0. Live environment proof (measured THIS host this session, not hearsay)

```
cargo check --offline = EXIT 0   (elapsed ~2.1 s; "Finished `dev` profile";
                                 w64devkit/x86_64 GNU linker on PATH via the
                                 authorised setup path)
→ the legal verification tool (cargo check) can now reach real completion here.
```

## 1. Mandatory amendments (lead, verbatim intent — non-negotiable)

### AMEND-A — PlaceState is PROJECTION-AWARE (replaces flat enum)

REJECTED as the load-bearing model:
```text
Uninit / Init / Moved / PartiallyMoved / Dropped   (single flat per-local enum)
```

REQUIRED model:
```text
Place = (root local, projection path)
PlaceState MUST preserve partial-move information PER Place/projection, e.g.:
    s               = Init
    s.field_a       = Moved
    s.field_b       = Init
simultaneously valid.
```
No tree/map/bitset is mandated now — implementation is an internal choice. The
contract is the invariant, not the concrete data structure.

`Dropped` MAY exist as a representable state, but its mere presence does NOT
authorise a DROP semantic decision in P1-B.

### AMEND-B — BorrowState is PROJECTION-AWARE (replaces single per-local state)

REJECTED as the load-bearing model:
```text
one BorrowState per root variable (e.g. collapsing s.field_a / s.field_b)
```

REQUIRED model — canonical identity is the **Place (local + projection path)**,
so that simultaneously:
```text
s.field_a -> Shared
s.field_b -> Mutable
```
Neither collapses to a single state of `s`. This reuses the P1-A projection
provenance discipline (no loss of projection identity).

### AMEND-C — `Expired` in BorrowState is NOT an NLL decision

P1-B maintains BorrowState as **representation + propagation only**. The
following are OGA-NLL semantics and are **OUT OF SCOPE** for P1-B (MUST NOT
infer/enforce/reject lifetime or conflict legality):
```text
Does this borrow expire here? / Is this borrow legal here? / Does it conflict?
```
Leaving a `Shared/Mutable -> Expired` transition **as a legal projection-aware
transition under the dataflow rules** does NOT mean P1-B applies NLL.

### AMEND-D — Dataflow engine is INFRASTRUCTURE, not an Authority

The engine must be generic. It must NOT contain Ownership acceptance rules, and
it must NOT invent verdicts. The only permitted chain:
```text
SemanticArena -> ArenaToMir -> MIR -> Generic Dataflow Infrastructure -> (future detectors)
```
The engine may produce an abstract state and a fixpoint. It does NOT decide any
OGA verdict. Ownership Gate remains the sole authority; any verdict-on-this-host
therefore stays Unavailable until an actually-compiled, evidence-producing
detector arm exists (B2 / evidence-gap discipline, consistent with
OGA-MOVE tri-state at ownership_gate.rs:997-1004).

## 2. R2 acceptance surface that P1-B MUST satisfy (extends, not replaces, the
   12 live AC-BORROW tests at ownership_gate.rs:2801-3101)

```text
R2.1  Generic CFG forward dataflow:
        - diamond CFG (A -> {B,C}; B|C -> D) reaches a join fixpoint
        - transfer applied per program point / block
        - worklist terminates under the lattice ordering
R2.2  PlaceState projection tests:
        - Init --Operand::Move--> Moved for whole Place
        - projection `s.field` move does NOT become a whole-root move
        - partial-move preservation: {s=Init, s.a=Moved, s.b=Init} live simultaneously
R2.3  BorrowState projection tests (independent, no gate rejection produced):
        - NotBorrowed -> Shared
        - NotBorrowed -> Mutable
        - Shared -> Expired
        - Mutable -> Expired
```

## 3. Closure Gate (revised — single `cargo check` + 32/32 is NOT enough)

P1-B is CLOSED only when ALL of:

```text
R2.1 Generic Dataflow          ✅
R2.2 Projection-aware Place    ✅
R2.3 Projection-aware Borrow   ✅
Fixpoint termination           ✅
No detector semantics          ✅
No Gate verdict changes        ✅
32 Ownership tests = 32/32     ✅
Baseline untouched             ✅
```

## 4. Frozen while P1-B runs (no opening, no touch)

```text
NO evaluate_borrow
NO borrow_check authorisation
NO NLL / DROP / DBLFREE
NO SemanticArena change
NO borrow_check.rs authority promotion
NO UAM/MOVE change
NO AST lowering
NO baseline repair
NO second MIR / Oracle / second authority
NO --force / pipeline / commit
```

## 5. Live-read anchors (this session, real file bytes — not narrative)

| Anchor | Location | Status |
|---|---|---|
| golden `BorrowFact` (authority) | semantic_arena.rs:234-247 | live |
| `borrow_facts` | semantic_arena.rs:297 | live |
| `borrow_fact_ids` | semantic_arena.rs:300 | live |
| `borrow_fact_for_node` | semantic_arena.rs:3077 | live |
| carrier consult (ONE site, no ctor) | arena_to_mir.rs:2704 (consult), ctor=0 | live |
| tri-state verdict (C1 template) | ownership_gate.rs:997-1004 | live |
| acceptance tests ac_borrow_* (12) | ownership_gate.rs:2801-3101 | live |
| PlaceState / BorrowState / Dataflow | ABSENT (to be built under this contract) | live |

## 6. Next / stop

P1-B Implementation WP = **AUTHORIZED under this amended contract only** (infra:
generic dataflow + projection-aware PlaceState/BorrowState; NO detector, NO
verdict, NO AST lowering). Upon completion: STOP -> P1-B Implementation +
Evidence Report only -> Team 1 Closure Review. No transition to P1-C
automatically. No detector `evaluate_borrow` yet. STOP awaiting Team 1 + lead.
