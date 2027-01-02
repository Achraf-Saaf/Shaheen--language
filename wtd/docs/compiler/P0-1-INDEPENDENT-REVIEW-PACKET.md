# Independent Review Packet — P0 Condition 1 (Ownership Gate Threat Model)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force. The owner approval sentence was recorded on 2027-01-02, but CAUTION is not lifted until a human independent reviewer posts per-threat and per-checklist responses on GitHub issue #4. Item 12 remains `Open`.
This packet is for an **independent** reviewer. The project owner's sign-off
(2026-12-30) does not satisfy independence.

## 1. Exact remaining blocker

Checklist item 12 in `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` §6 requires the
threat catalog (T1–T16) to be reviewed by a **second reviewer independent of
the author of the threat model and of the gate code**. The only sign-off on
record is the project owner's (§7.6), which is not independent. Until an
independent reviewer signs off, item 12 stays `Open` and CAUTION is not lifted.

## 2. Documents to review

1. `docs/compiler/THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` — threat model, trust
   boundaries, threat catalog T1–T16, checklist, residual risks.
2. `docs/compiler/SECURITY-REVIEW-FINDINGS-P0-1.md` — security review findings.
3. `docs/compiler/P0-4-SIGNED-RELEASE-PLAN.md` — signed release evidence.
4. `docs/compiler/P0-1-INDEPENDENT-REVIEW-RESPONSES.md` — tracking document where
   the independent reviewer records per-threat (T1–T16) and per-checklist (1–12)
   responses and the sign-off block.

## 3. Code references (src/main.rs)

- Route selection: `use_arena = raw_args.contains("--arena")` (line 1247).
- Arena route gate block (inside `if use_arena`): local `sema`, lines ~2638–2690.
- Legacy route gate block ("Path B"): local `sema_arena`, lines ~3367–3420.
- `materialized:` sites: lines 2672 and 3411, both dynamic
  (`sema.move_facts_materialized` / `sema_arena.move_facts_materialized`).
- Gate report construction sites set `oracle_consulted: false` (lines 12240,
  12646).

## 4. Threat catalog (T1–T16)

T1 Verdict fabrication — mitigated by tri-state verdict; `overall_verdict` pure
function.
T2 Oracle consultation — `oracle_consulted` always `false`.
T3 Supplementary inputs vetting verdict — inputs are `Option` hints only.
T4 `materialized` flag spoofing — dynamic on both routes, never literal `true`.
T5 Missing canonical table → Accept — missing ⇒ `Unavailable`.
T6 Un-anchored provenance — emitted facts without records ⇒ `Failed`.
T7 False Copy / false Move — golden facts never executed ⇒ `Failed`.
T8 Double-free / use-after-free / re-destroy — OGA-DBLFREE state machine.
T9 Cross-route verdict divergence — route selection is caller-selectable via
`--arena` and `--legacy`; conflicting flags are rejected; every selectable
route must fail closed.
T10 TOCTOU: MIR mutated after gate — gate runs after pass pipeline, read-only.
T11 Drop schedule gaps — 1:1 record↔emission audit.
T12 Storage lifetime (OGA-NLL) gaps — missing markers ⇒ `Unavailable`.
T13 Unregistered dropped types ⇒ `Unavailable`.
T14 Diagnostic tampering — diagnostics assembled after verdict.
T15 Source span / position influence — positions diagnostic only.
T16 Unanchored allocator handles — coverage only, never changes verdict.

## 5. Checklist (items 1–11 Done; item 12 Open)

Items 1–11 are marked Done with evidence in the threat model §6. Item 9:
route selection is caller-selectable via `--arena`/`--legacy`; conflicting
flags are rejected and every selectable route fails closed. Item 12 is Open
pending a human independent reviewer posting per-threat and per-checklist
responses on GitHub issue #4.

## 6. Verification commands

Run from the project root (`wtd/`), with the environment set up
(`source ./setup_env.sh`):

- `cargo test --test ownership_adversarial_fuzz_p0_2`
- `cargo test --test ownership_gate_e2e_halt`
- `cargo test --test ownership_borrow`
- `cargo test --test ownership_field_store`
- `cargo test --test phase4_gate_corpus_coverage`

Expected: all pass, no ICE, no AcceptedWrong.

## 7. Exact sign-off required (independent reviewer)

The reviewer must sign off **per threat** (T1–T16) and **per checklist item**
(1–12). A blanket "Accept" without per-item lines is not sufficient.

### 7.1 Per-threat sign-off (T1–T16)

For each threat, the reviewer writes one line:

`T<n>: <Accept | Reject | Conditional> — <one-sentence reason>`

Example:
`T1: Accept — tri-state verdict and pure overall_verdict prevent fabrication.`

### 7.2 Per-checklist-item sign-off (1–12)

For each item, the reviewer writes:

`Item <n>: <Done | Open | Disputed> — <evidence or reason>`

### 7.3 Overall verdict

`Overall: <Accept | Reject | Conditional>`

### 7.4 Sign-off template (independent reviewer)

Fill in and return. Do not leave any field blank.

- Reviewer name / identity:
- Affiliation (must be independent of the author and of the gate code):
- Date:
- Scope checked (threat catalog T1–T16, checklist items 1–12):
- Documents reviewed:
- Independent findings / disagreements:
- Verdict (Accept / Reject / Conditional):
- Signature (typed name is acceptable):

## 8. What does NOT lift CAUTION

CAUTION remains in force. The owner approval sentence was recorded on
2027-01-02, but CAUTION is not lifted until a human independent reviewer
posts per-threat and per-checklist responses on GitHub issue #4. Item 12
remains `Open` pending those responses. AI-assisted review does not count.
