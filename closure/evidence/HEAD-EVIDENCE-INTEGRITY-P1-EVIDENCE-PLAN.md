# HEAD-EVIDENCE-INTEGRITY-P1 — Production Evidence Hygiene: EVIDENCE PLAN

**Status:** DRAFT FOR REVIEW — **no implementation authorized**
**Companion to:** `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-CONTRACT.md`
**Baseline:** `HEAD 7d0ac19f06b64c7a2d0da6d438fcfb022169f189` / tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b`

> Independent of the lost historical M1 candidate. Does not reopen it, does not restore M1 provenance, does not close B1-F7, Driver Reachability, or M1, and does not authorize an Integration Sweep. Historical M1 baseline remains **PERMANENTLY UNAVAILABLE**.

---

## 0. Execution state of this plan

| Evidence point | Status |
|---|---|
| EP-0 Baseline attestation | **EXECUTED** |
| EP-1 Defect confirmation at HEAD | **EXECUTED** |
| EP-2 … EP-8 | **PLANNED — blocked on contract approval and implementation** |

EP-0 and EP-1 required **no build**, because all four defects are decidable by reading committed source. That is the single most important property of this track: the diagnosis does not depend on anything the M1 loss destroyed.

---

## 1. Preconditions

### IMP-0 — Clean implementation worktree (blocking)

The live worktree is dirty: 216 porcelain entries; 92 under `wtd/src`+`wtd/tests`; 55 tracked files changed (**+17,633 / −11,136**); 137 untracked; 23+11 deletions; `wtd/src/main.rs` among the modified.

Implementation must occur in a **clean detached worktree at `7d0ac19`**. Any evidence produced from the live worktree is void, because the live worktree does not correspond to the attested baseline.

### IMP-1 — Committed-blob sourcing

Every source file consulted for design and every file the test harness reads must be the **committed blob**. Not the worktree file. Four of the seven track-relevant files happen to be clean in the live worktree; `main.rs` is not, so a worktree read would silently substitute different content.

### IMP-2 — Byte-exact extraction, verified

`core.autocrlf=true` on this machine. Worktree sizes exceed blob sizes (`determinism.rs` 7,246 on disk vs **7,034** in the object). Any extraction must be verified with:

```
git hash-object --no-filters <file>   ==   git rev-parse HEAD:<path>
```

All eight files cited by the contract were verified this way.

### IMP-3 — No writes to the live worktree

Deliverables go to `closure/evidence/`. No source, test, golden, manifest, or patch file is created or modified by this track.

---

## 2. Anti-shadowing mechanisms

The failure mode this whole contract exists to prevent is an evidence artifact that *passes for the wrong reason*. Four mechanisms make that mechanically hard.

### ASM-1 — Oracle independence

The expected value in every negative control must be derived from a source that **cannot be the artifact under test**. If the control computes "what the answer should be" from the same data it is checking, it is void by construction.

*Application:* the `ast_to_mir` witness hash in NC-1 must be produced by an invocation whose result never reaches the checker.

### ASM-2 — Stdout suppression, not stdout parsing

Every evidence consumer test runs with the producer's stdout **captured and discarded**, never parsed. If a classification can be recovered from prose or from the mere presence of text on stdout, the mechanism has failed.

This directly tests INV-E4 and NC-4, and it is why the contract removes hand-written headers rather than adding better ones.

### ASM-3 — Pre-recorded artifact identity

Every artifact's content hash is recorded **before** any check executes. A check that reads a file written after the check started is void. Guards against the checker and the producer sharing a mutable surface.

### ASM-4 — Witness distinctness

The two witness pipelines (`ast_to_mir` and `ArenaToMir`) must be provably **distinct code paths**, established by an entry counter incremented inside each lowering function — **not** by observing that their output hashes differ.

If the two witnesses could ever share a process-global cache or arena and produce identical output, NC-1 would be vacuous: everything would match everything. Distinctness by hash difference is not sufficient evidence of distinctness.

---

## 3. Evidence points

### EP-0 — Baseline attestation ✅ EXECUTED

| Item | Value |
|---|---|
| HEAD | `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` |
| TREE | `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| branch | `milestone/i9.3` |
| working tree | **dirty** — 216 porcelain entries; `main.rs` modified |
| `headnorm` | exact export of this tree, 1,653/1,653 entries — a HEAD export, **not** an M1 candidate |
| blob verification | 8/8 files verified `hash-object --no-filters` == blob OID |

### EP-1 — Defect confirmation at HEAD ✅ EXECUTED

Each defect is established by committed-source reading with exact lines. Summary; full citations in contract §2.

| Defect | Site | Established fact |
|---|---|---|
| **D1** | `build_fingerprint.rs:38` vs `determinism.rs:67` | `pipeline: "arena"` literal over an `ast_to_mir` artifact; `collect_fingerprint` has no authority parameter |
| **D1′** | `build_fingerprint.rs:40` vs `determinism.rs:92-97` | manifest declares `O0`; six passes actually ran |
| **D2** | `certification.rs:595,605` | `OldPipelineOutput` / `ArenaPipelineOutput` field-identical, no authority field, no `Serialize` — authority carried by type and function name only |
| **D3** | `compiler_fingerprint.rs:3-14` | manifest carries **no artifact hashes at all**; `optimization: "debug"` contradicts `"O0"` |
| **D3′** | `main.rs:188` | `read_to_string(path).unwrap_or_default()` → `""`; no emptiness check on this path → origin of `input_hash = d41d8cd9…` |
| **D3″** | `build_fingerprint.rs:82` | `llvm_version` falls back to the **guessed literal `"18.1.0"`** |
| **D3‴** | `compiler_fingerprint.rs:60-69` | `Get-Date` local time emitted with a literal `Z` suffix — timestamp wrong by the UTC offset |
| **D4** | `main.rs:910-911` | LLVM IR printed under header `--- كود MIR IR ---`; the first label is **false** |
| **D4′** | `main.rs:917-927` | the same LLVM IR string printed **twice** under two contradictory headers |
| **D4″** | `certification.rs:35-41` | `Stage` has no `MIR-opt` variant — MIR-opt is **not representable** |
| **OBS-1** | `determinism.rs:66→103`, `certification.rs:463→496`, `540→570` vs `main.rs:720→904` | 3 of 4 evidence paths resolve IR against an arena that never minted the MIR's TypeIds; **production is the only correct one** |

**Optimizer-state asymmetry, also established at EP-1:**

| Path | PassManager | LLVM artifact |
|---|---|---|
| production `real_main` | yes, `:796-800` before `:901` | **post** |
| `certification::run_old_pipeline` | never constructed | **pre** |
| `certification::run_arena_pipeline` | never constructed | **pre** |
| `determinism::run_determinism_pipeline` | yes, `:79-101` | **pre** — `:98-100` hashes optimized `opt_funcs`, `:104` generates IR from unoptimized `mir_functions` |

⟹ one manifest publishes `mir_opt_hash` and `llvm_ir_hash` belonging to two different optimization states, with nothing recording it.

### EP-2 — Authority anchor is non-forgeable

Implements contract §4.1–4.2. Demonstrates:
1. `LoweringAuthority` cannot be constructed by a caller in any way short of executing a real lowering call.
2. The nonce returned by the lowering call is distinct per invocation.
3. A manually assembled struct claiming `ArenaToMir` is either impossible to build or is rejected.
4. **Both** pipeline outputs carry an `ArtifactAnchor`; the two output types are no longer field-identical.

Closes: INV-E1. Negative controls NC-1, NC-2.

### EP-3 — Stage classification with stdout suppressed

Implements contract §4.4. Under ASM-2, present MIR, MIR-opt and LLVM-IR bodies to the consumer and require correct classification **with producer stdout discarded**. Additionally:
- a `LlvmIr` body forced through the MIR emission path is rejected or fails to compile;
- exactly **one** emission per artifact, one anchor, one stage token;
- the `--- كود MIR IR ---` header and the duplicate emission are gone.

Closes: INV-E2, INV-E4. Negative controls NC-4, NC-5.

### EP-4 — Manifest validation

Implements contract §4.3 rules V1–V7. Each rule gets a violating manifest that must be **refused, not emitted**. Concretely: empty `binary_identity`; `"unknown"` in any field; `fixture_identity = d41d8cd9…`; empty `stage_anchors`; stage coverage missing while optimizer execution is claimed; `source_identity` without a content digest; `determinism` without a measured run count.

Closes: INV-E3. Negative controls NC-3, NC-6.

### EP-5 — Witness re-derivation *(the decisive point)*

Implements contract §4.0 layer 2. Re-runs both pipelines over one fixture and compares each witness hash against the presented artifact.

The single case that matters is **NC-7**: a self-consistent manifest that **claims `ArenaToMir` while carrying `ast_to_mir` output**. This is F7's N6 in a new setting — a manifest that agrees with itself and is still false. If the witness re-derivation does not catch NC-7, the design has failed and order §8 is not answered, regardless of how clean the anchor looks.

Closes: INV-E1 at the level that matters, INV-E5.

### EP-6 — Arena identity observability (OBS-1)

Implements contract §4.2. Records `arena_lowering_id` and `arena_codegen_id` and demonstrates the divergence is **observable** on the three divergent paths and **absent** on the production path.

**Detection only.** No repair is authorized. A passing EP-6 means the defect became visible — it does **not** mean the defect was fixed, and no report may describe it as fixed.

### EP-7 — Source identity under a dirty tree

Implements contract §4.5. With a known local modification in place, the manifest must report **dirty plus a content digest differing from the committed digest** — not a clean-looking commit id. Also: the `Get-Date` `Z`-suffix defect must be corrected to genuine UTC, and `git_commit` alone must be insufficient to satisfy `source_identity`.

Closes: INV-E5. Negative control NC-9.

### EP-8 — Regression guard, demonstrated against HEAD

**Each test from EP-2…EP-7 must first be demonstrated to FAIL against unmodified HEAD content, and to pass only after the corresponding fix.**

A test that passes before its fix proves nothing and is void. This mirrors the discipline that made F7's falsification decisive rather than decorative.

Additionally, EP-8 asserts the four HEAD defects remain **detectable** — i.e. the guard would notice if `pipeline` were ever re-hardcoded, if MIR-opt were dropped from the stage enum, or if the `:910` false header were reintroduced.

---

## 4. Negative controls

| ID | Control | Oracle (per ASM-1) | Must demonstrate |
|---|---|---|---|
| **NC-1** | `ast_to_mir` artifact → `ArenaToMir`-only authority check | witness hash from an independent invocation | **Rejected**, and rejected on **witness hash mismatch**, not on a label |
| **NC-2** | `collect_fingerprint`-equivalent over `ast_to_mir` output | the lowering call itself | authority is `AstToMir`; any `ArenaToMir` result is a **hard failure**, not a warning |
| **NC-3** | `--build-fingerprint /nonexistent.sha` | filesystem: path does not exist | **no** `compiler_build.json`; non-zero exit; diagnostic naming the path |
| **NC-4** | MIR / MIR-opt / LLVM-IR to the consumer, **stdout suppressed** | the anchor, not stdout | all three classified correctly |
| **NC-5** | force `LlvmIr` body through the MIR emission path | type system + emitter | impossible by construction; forced attempt is a compile error or hard rejection |
| **NC-6** | `binary_identity = "unknown"`; `fixture_identity = d41d8cd9…` | literal sentinel values | both **rejected** by V1 / V3 |
| **NC-7** | manifest claims `ArenaToMir`, body is `ast_to_mir` output | witness re-derivation | **caught.** The F7-N6 analogue. Mandatory |
| **NC-8** | compare `arena_lowering_id` vs `arena_codegen_id`, three divergent paths | arena instance ids | divergence **observed and reported**; no repair attempted |
| **NC-9** | `git rev-parse HEAD` in a tree with a known local modification | an out-of-band digest of the modified file | manifest reports **dirty + differing content digest** |

**Voidness rule.** Any control whose oracle is derived from the artifact under test is **void** and must be redesigned. Recorded, not silently dropped.

---

## 5. Provenance tests

These test *the evidence apparatus itself* — the checks that keep the evidence honest.

| ID | Test |
|---|---|
| **V1** | The harness binary that mints anchors is the same binary under test; no second build, no shadow `shahin` on `PATH` |
| **V2** | No test reads a source file from the live dirty worktree — committed blobs only (IMP-1) |
| **V3** | Fixture bytes are hashed and recorded before the run; a fixture that fails to hash aborts the run |
| **V4** | The checker never reads the anchor's human-readable label field; a run where that field is deliberately corrupted must still produce the same verdict (contract §4.2-1) |
| **V5** | Witness pipelines are provably distinct by **entry counter**, not by output difference (ASM-4) |
| **V6** | No test is satisfied by golden-file comparison alone; goldens are not regenerated by this track |

**V4 is the sharpest of these.** If corrupting the label changes the verdict, the design has fallen back to exactly the label-based reasoning order §8 forbids.

---

## 6. Measurement discipline

Traps encountered while producing EP-0/EP-1, recorded so later work does not repeat them:

1. **`core.autocrlf=true`** — worktree file sizes exceed blob sizes. Quoting a worktree size as a HEAD size is wrong.
2. **`Out-File -Encoding utf8`** adds a BOM and rewrites line endings, silently changing bytes. Use `git cat-file blob <oid>` with byte-faithful redirection.
3. **A hand-rolled SHA-1 helper in Python disagreed with git** while the extracted bytes were in fact correct. Trust `git hash-object --no-filters` over any reimplementation of blob hashing.
4. **`Select-String` against NUL-separated `tree.nul`** reports a match for every term in a single line. Split on NUL first.
5. **Truncated tool output** must not be paraphrased into a stated measurement. The `+17,633 / −11,136` totals were re-measured after the first draft carried an unverified `−11,036`.

---

## 7. Gating graph

```
EP-0 ✅  ──┬─> EP-1 ✅ ──> CONTRACT APPROVAL ──┐
           │                                  │
           └─> IMP-0 clean worktree ─────────┤
                                              v
                     ┌────────────────────────┼────────────────────────┐
                     v                        v                        v
              EP-2 authority            EP-3 stages              EP-4 manifest
                     │                        │                        │
                     └────────────┬───────────┴────────────────────────┘
                                  v
                          EP-5 witness  ◄── decisive; failure here voids the design
                                  │
                  ┌───────────────┼───────────────┐
                  v               v               v
             EP-6 arena      EP-7 source    EP-8 guard
             (detect only)                    │
                                             v
                                        ACCEPTANCE
```

**Gate A** — no implementation before contract approval.
**Gate B** — EP-5 must pass before any acceptance claim. NC-7 is the specific test.
**Gate C** — EP-8 requires every prior test to have been shown failing on unmodified HEAD first.
**Gate D** — EP-6 may never be reported as a fix.

---

## 8. Acceptance self-assessment

| Criterion | Status |
|---|---|
| A1 `pipeline` derived from the lowering call, not a literal | designed, contract §4.1 — **unimplemented** |
| A2 Authority provable without reading a label | designed, §4.0/§8 — **unimplemented, unproven** |
| A3 One manifest schema | designed, §4.3 — **unimplemented** |
| A4 No guessed/defaulted/`"unknown"` field reaches an emitted manifest | designed, V1–V7 — **unimplemented** |
| A5 `d41d8cd9…` structurally impossible | designed, V3 + NC-3 — **unimplemented** |
| A6 MIR / MIR-opt / LLVM IR separable with stdout suppressed | designed, §4.4 + NC-4 — **unimplemented** |
| A7 False header and duplicate emission removed | designed, §4.4 — **unimplemented** |
| A8 PassManager state measured with `entry_point` | designed, §4.4 — **unimplemented** |
| A9 OBS-1 detectable, no fix attempted | designed, INV-E6 + NC-8 — **unimplemented** |
| A10 Implementation bound to a clean worktree | **in force now**, IMP-0 |

**Honest status: A1–A9 are design claims, not established facts.** Nothing in this plan has been executed except EP-0 and EP-1. The design is offered for review precisely because it is unproven; it must not be described as satisfying order §8 until EP-5 passes.

---

## 9. Non-claims

This track explicitly does **not** claim:

- that M1 is closable, or that anything here bears on M1's historical state;
- that the production `[0,0]` LLVM output is a regression test — that conversion still requires a trustworthy source baseline that does not exist;
- that OBS-1 is fixed;
- that any evidence has been produced beyond EP-0 and EP-1;
- authorization for F7-I1, Integration Sweep, or M1 Closure Review.

Historical M1 baseline: **PERMANENTLY UNAVAILABLE**. Unchanged by this track.

---

## 10. Deliverables

| # | File | Path | State |
|---|---|---|---|
| 1 | Contract | `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-CONTRACT.md` | written, draft for review |
| 2 | Evidence plan | `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-EVIDENCE-PLAN.md` | this document |

**STOP at contract review.** No source changes. No build. No golden regeneration. No M1 reopening. No Integration Sweep.

> One correction, stated rather than silently amended: the contract's first draft carried `−11,036` for the worktree deletion total. Re-measured: **`−11,136`** across 55 changed files. The corrected figure is in the delivered contract. No verdict depended on it.