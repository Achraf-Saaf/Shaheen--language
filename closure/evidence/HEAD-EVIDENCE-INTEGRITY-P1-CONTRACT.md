# HEAD-EVIDENCE-INTEGRITY-P1 — Production Evidence Hygiene: CONTRACT

**Status:** DRAFT FOR REVIEW — **no implementation authorized**
**Track:** NEW INDEPENDENT TRACK (independent of the lost historical M1 candidate)
**Baseline:** `HEAD 7d0ac19f06b64c7a2d0da6d438fcfb022169f189` / tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b`
**Scope:** four evidence-integrity defects, and nothing else.

> This contract does **not** reopen the historical M1 candidate, does not claim to restore M1 provenance, and does not close B1-F7, Driver Reachability, M1, or authorize an Integration Sweep. The historical M1 baseline remains **PERMANENTLY UNAVAILABLE**.

---

## 1. Baseline integrity record (order §7)

### 1.1 Identity — verified

```
HEAD          7d0ac19f06b64c7a2d0da6d438fcfb022169f189
TREE          85ea4dc27eb15c824a8ca1b4329916087672bb1b
branch        milestone/i9.3
```

Both match the order exactly.

### 1.2 Working-tree state — **DIRTY; this is a hard implementation precondition**

```
porcelain entries                          216
  ??  untracked                             137
  M   unstaged modified                      30
  D   unstaged deleted                       11
  D   staged deleted                         23
  MM  staged+unstaged modified                8
  M   staged modified                         7
entries under wtd/src or wtd/tests           92
tracked files changed                        55   (+17,633 / -11,136)
```

Status of the files this track touches:

| File | Worktree vs HEAD |
|---|---|
| `wtd/src/determinism.rs` | **clean** (matches HEAD) |
| `wtd/src/build_fingerprint.rs` | **clean** |
| `wtd/src/certification.rs` | **clean** |
| `wtd/tests/golden_test.rs` | **clean** |
| `wtd/src/main.rs` | **` M` MODIFIED** |
| `wtd/src/compiler_fingerprint.rs` | **clean** |

**Precondition IMP-0 (blocking).** Implementation **must not** occur in the live worktree. It must occur in a **clean detached worktree at `7d0ac19`**, and every file read for design must be the **committed blob**, not the worktree file. This contract's citations are all to committed blob content, extracted byte-exact and verified with `git hash-object --no-filters` against the blob OID:

| Path | Blob size | Blob OID (12) |
|---|---|---|
| `wtd/src/determinism.rs` | 7,034 | `c522ba33…` → verified `32069a86bf69` |
| `wtd/src/build_fingerprint.rs` | 4,060 | verified `27c44f83d984` |
| `wtd/src/certification.rs` | 38,550 | verified `d882ca9e7bd2` |
| `wtd/src/main.rs` | 38,533 | verified `4132a6982039` |
| `wtd/tests/golden_test.rs` | 12,071 | verified `ad66b9550a78` |
| `wtd/src/lib.rs` | 186,648 | verified `bd0b34459cfa` |
| `wtd/src/compiler_fingerprint.rs` | 2,965 | verified — |
| `wtd/src/pass_manager/manager.rs` | 9,167 | verified — |

> **Measurement note.** `core.autocrlf=true` on this machine, so worktree files are larger than their blobs (e.g. `determinism.rs` 7,246 on disk vs 7,034 in the object). An earlier F7 report line quoted worktree sizes as HEAD sizes; the blob sizes above are authoritative. The correction does not change any verdict, which rests on OID comparison.

`headnorm` is an exact export of this tree (1,653/1,653 entries) and may be used as an independent representation — **it is a HEAD export, not an M1 candidate.**

---

## 2. Defect evidence — all four confirmed at HEAD, with mechanisms

Every item below is derived from committed blob content. **None requires a build to establish.**

### D1 — `pipeline: "arena"` describes an `ast_to_mir` artifact

```
build_fingerprint.rs:26   pub fn collect_fingerprint(report: &DeterminismReport, deterministic: bool)
build_fingerprint.rs:38       pipeline: "arena".into(),          <-- string literal
determinism.rs:67-74       let (mut mir_functions, _) = crate::ast_to_mir::generate_mir_from_program(...)
```

`collect_fingerprint` receives **no authority input**. The `pipeline` value is a constant, while every hash it publishes (`mir_hash`, `mir_opt_hash`, `llvm_ir_hash`) is derived from `ast_to_mir` output. The function name `ast_to_mir` is in the same file that stamps `"arena"`.

**Compounding contradiction, same file pair:**

```
build_fingerprint.rs:40       optimization: "O0".into(),
determinism.rs:92-97          run_pass: canonicalize, constant-fold, dce,
                                        copy-propagation, gvn, licm      <-- 6 passes
```

The manifest declares `O0` for an artifact that was run through six optimization passes.

### D2 — No independent authority anchor

```
certification.rs:443   pub fn run_old_pipeline(source: &str) -> OldPipelineOutput
certification.rs:520   pub fn run_arena_pipeline(source: &str) -> ArenaPipelineOutput
certification.rs:595   pub struct OldPipelineOutput  { parser_ok, parser_errors, semantic_valid,
certification.rs:605   pub struct ArenaPipelineOutput { semantic_errors, mir_functions,
                                                         mir_errors, llvm_ir }   <-- identical
```

`OldPipelineOutput` and `ArenaPipelineOutput` are **field-for-field identical**. Neither derives `Serialize`, and **neither carries any authority, stage, arena, or binary field.** The sole signal distinguishing an `ast_to_mir` artifact from an `ArenaToMir` artifact is **the Rust type and the function name** — i.e. naming convention.

### D3 — Manifest is vacuous, unfalsifiable, and partly guessed

**`BuildFingerprint`** (`build_fingerprint.rs:6-24`, 18 fields):

| Field | Line | Problem |
|---|---|---|
| `pipeline` | 38 | hardcoded `"arena"` (D1) |
| `optimization` | 40 | hardcoded `"O0"`, contradicted by `determinism.rs:92-97` |
| `llvm_version` | 68-83 | reads a hardcoded relative path; on failure returns the **guessed literal `"18.1.0"`** |
| `git_commit` | 56-66 | returns `"unknown"` on failure |
| `binary_hash` | 85-93 | returns `"unknown"` on failure |
| `deterministic` | 26 | caller-supplied; `main.rs:194` sets `true` with the comment *"single run is internally consistent"* — **asserted, never established** |
| — | — | **no** PassManager state, **no** fixture identity, **no** per-stage artifact identity |
| — | — | **no validator**: nothing rejects `""`, `"unknown"`, or a guessed value |

**`CompilerFingerprint`** (`compiler_fingerprint.rs:3-14`, 9 fields) — the block written into `determinism.json` via `main.rs:168`:

- contains **no artifact hashes at all** (no `input_hash`, `mir_hash`, `llvm_ir_hash`) ⟹ it identifies nothing about what was compiled;
- `optimization: "debug"` (`:52`) — **contradicts** `build_fingerprint`'s `"O0"` for the same compiler;
- `specification_version` / `grammar_version` hardcoded `"1.0"` (`:54-55`);
- `chrono_now()` (`:60-69`) shells out to PowerShell `Get-Date -Format 'yyyy-MM-ddTHH:mm:ssZ'` — that returns **local time with a literal `Z` suffix** ⟹ the recorded build timestamp is **wrong by the UTC offset** and is itself untrustworthy provenance.

**Vacuous-manifest mechanism (one-line reproduction):**

```
main.rs:186   if raw_args.iter().any(|a| a == "--build-fingerprint") {
main.rs:188       let source = ... std::fs::read_to_string(path).unwrap_or_default()
                                                             ^^^^^^^^^^^^^^^^^^^^^^^ failed read => ""
main.rs:193   let report = run_determinism_pipeline(&source);        // source == ""
main.rs:196   let fingerprint = collect_fingerprint(&report, true);
main.rs:199   std::fs::write("compiler_build.json", &json)           // exit 0, no warning
```

There is **no emptiness check** on this path — contrast `main.rs:144-147`, where the determinism path *does* check `source.is_empty()` and exits 1. Therefore:

```
shahin --build-fingerprint /nonexistent.sha
  -> compiler_build.json written, exit code 0, no diagnostic
  -> input_hash = MD5("") = d41d8cd98f00b204e9800998ecf8427e
  -> pipeline   = "arena"
  -> optimization = "O0"
```

This is the origin of the `d41d8cd9…` observation recorded during F7.

### D4 — Evidence stages are not distinguishable; stdout carries a false label

**No MIR-opt stage exists:**

```
certification.rs:35-41   pub enum Stage { Parser, Semantic, MIR, LLVM, Runtime }
```

`MIR-opt` is **not representable**. `Stage` is used for old-vs-arena *comparison* (`StageResult`, `:77`), never to label a produced artifact.

**stdout mislabels the artifact and prints it twice:**

```
main.rs:899   println!("4c️⃣ جاري تحويل MIR إلى LLVM IR...");
main.rs:901   let mir_ir = generate_ir_from_mir(...);        // produces LLVM IR
main.rs:910   println!("--- كود MIR IR ---");                // header says MIR IR
main.rs:911   println!("{}", mir_ir);                        // ...but this is LLVM IR
main.rs:917   let ir_code = mir_ir;                         // same string, aliased
main.rs:920   println!("--- كود LLVM IR ---");               // second header
main.rs:921-925  println!("{}", ir_code);                   // the SAME LLVM IR again
```

The **identical LLVM IR string is emitted twice under two contradictory stage headers**, and the first header is **factually false**. MIR and MIR-opt are never emitted at all. A consumer cannot separate MIR from MIR-opt from LLVM IR: two of the three are absent, and the third is double-labeled.

**Optimizer state is asymmetric and unrecorded:**

| Path | PassManager? | Resulting LLVM artifact |
|---|---|---|
| production `real_main` | **yes**, `main.rs:796-800` before `:901` | **post**-PassManager |
| `certification::run_old_pipeline` | **never constructed** | **pre**-PassManager |
| `certification::run_arena_pipeline` | **never constructed** | **pre**-PassManager |
| `determinism::run_determinism_pipeline` | yes, `:79-101` | **pre**-PassManager — IR is generated at `:104` from `mir_functions`, while `:98-100` hashes the *optimized* `opt_funcs` |

The determinism manifest therefore publishes `mir_opt_hash` and `llvm_ir_hash` that belong to **two different optimization states**, with nothing recording the difference.

### OBS-1 — Authority anchor must expose (not fix) an arena-identity divergence

This is **in scope only as something the anchor must be able to reveal.** Fixing it is explicitly **out of scope** (it would be a semantic change).

`mir_to_ir::generate_ir_from_mir` resolves types from the arena it is handed (`MirToIr::new(module_name, &*type_arena)`). Three of the four evidence paths hand it an arena that never minted the MIR's TypeIds:

| Path | arena used for MIR | arena used for IR | same? |
|---|---|---|---|
| `main.rs:720,724` → `main.rs:904` | `sema` | `&mut sema` | ✅ **yes** |
| `determinism.rs:66` → `determinism.rs:103` | `semantic` | **fresh** `type_arena` | ❌ no |
| `certification.rs:463` → `certification.rs:496` | `semantic` | **fresh** `type_arena` | ❌ no |
| `certification.rs:540` → `certification.rs:570` | `sema` | **fresh** `type_arena` | ❌ no |

**The anchor must record the arena instance identity on both sides so this divergence becomes machine-detectable.** The contract does **not** authorize changing which arena is passed.

---

## 3. Real anchors available at HEAD

The design must build on what exists, not around it.

| Anchor | Location | Property |
|---|---|---|
| `PassManager::run_count()` | `pass_manager/manager.rs:220`; field `:23`; incremented `:139` | real counter — **but incremented only inside `run_pass` (`:79`), not `run_pipeline` (`:49`)**. A path using `run_pipeline` reads `0`. ⟹ entry point must be recorded **too**. |
| `PassContext.current_pass` | `pass_manager/context.rs:29` | populated `String` |
| `PassContext.pipeline_stage` | `pass_manager/context.rs:31` | populated `String`; `determinism.rs:91` sets `"mir-pipeline"` |
| `binary_self_hash()` | `build_fingerprint.rs:85-93` | hashes `std::env::current_exe()` — a **genuine** binary identity; only weakness is the `"unknown"` fallback |
| `generate_ir_from_mir` | `mir_to_ir.rs` | **single chokepoint**; all three call sites pass a `&mut SemanticArena` ⟵ arena identity is mechanically checkable here |
| `generate_mir_from_program` / `ArenaToMir::generate_mir` | `ast_to_mir.rs` / `arena_to_mir.rs` | **two distinct lowering entry points** ⟵ authority can be bound at exactly these two |

---

## 4. The contract

### 4.0 Design principle — claims versus proof

An evidence field is a **claim**. A self-consistent claim proves nothing; this is precisely the N6 failure mode F7 identified. Therefore the contract is built on two layers, and **layer 2 is what satisfies order §8**:

- **Layer 1 — Anchor.** A machine-generated record emitted by the producing stage.
- **Layer 2 — Witness re-derivation.** A verifier that **re-runs** the named pipeline and compares **content hashes**. An `ast_to_mir` artifact re-derives to the `ast_to_mir` witness and *cannot* match the `ArenaToMir` witness.

**No invariant in this contract may be satisfied by a label, a field name, a type name, or stdout formatting.** Where a label exists it is a *cross-check* on layer 2, never a substitute.

### 4.1 P1-A — Pipeline provenance (mechanically generated)

**Requirement.** Introduce a lowering-authority value that is **only constructible by the lowering call itself**, and record it on every artifact.

```
enum LoweringAuthority { AstToMir, ArenaToMir }
```

**Constraints.**

1. The enum's variants are **not publicly constructible** by a caller. Construction happens only inside a wrapper that the two lowering entry points call, and the wrapper returns the authority **together with** a value produced by that call (a lowering-instance nonce). A caller cannot obtain `ArenaToMir` without an `ArenaToMir` call having occurred.
2. `pipeline` / `lowering_authority` in the manifest is **derived from that value**, never a literal. A string literal must not exist anywhere in the provenance path.
3. The authority is recorded as a **stable machine token**, and additionally as a **hash of the lowering instance nonce**, so two runs of different authorities cannot collide by naming.
4. `optimization` is **removed as a hardcoded field** and replaced by the measured PassManager state of §4.4. A literal `"O0"` or `"debug"` may not appear in any provenance constructor.

**Rejected alternative.** A `pipeline: String` parameter on `collect_fingerprint`. This is exactly the current defect in a new coat: a caller-supplied label that can go stale, which order §3-P1-A forbids and order §8 rejects.

### 4.2 P1-B — Authority anchor (independent, not human-readable)

**Requirement.** Every artifact carries an `ArtifactAnchor` minted by the wrapper of §4.1, containing at minimum:

| Field | Source | Must be |
|---|---|---|
| `lowering_authority` | §4.1 value from the actual call | non-forgeable token |
| `lowering_instance_nonce` | returned by the lowering call | `u64`, distinct per call |
| `evidence_stage` | `EvidenceStage` of §4.4, set by the producing stage | enum, not string |
| `arena_lowering_id` | `SemanticArena` instance id at lowering time | `u64` |
| `arena_codegen_id` | `SemanticArena` instance id at `generate_ir_from_mir` time | `u64` |
| `pass_manager` | §4.4 | struct, never a literal |
| `artifact_hash` | hash of the artifact body | `String` |
| `binary_identity` | hash of the running executable | `String`, **no `"unknown"` fallback** |
| `source_identity` | §4.5 | struct |

**Constraints.**

1. **No field may be a human-readable label standing alone.** `label()` may exist for display but a verifier must never accept it as proof.
2. `OldPipelineOutput` and `ArenaPipelineOutput` must **stop being field-identical** and must both carry an `ArtifactAnchor`. Renaming alone is insufficient; the anchor is the requirement.
3. The `SemanticArena` instance identity requires an **additive, non-semantic** change: a process-unique monotonic id assigned at construction and exposed by a getter. This is an observation channel, not a behavior change.
4. **OBS-1 consequence:** a consumer must be able to compute `arena_lowering_id == arena_codegen_id` and **observe it to be false** on three of four paths. The contract requires the *observation*; it does **not** authorize correcting the arena.

### 4.3 P1-C — Manifest schema

**Requirement.** One manifest schema, replacing the two divergent ad-hoc structs, validated on construction.

```
struct EvidenceManifest {
    schema_version          : String   // pinned, not "1.0" free text
    source_identity         : SourceIdentity
    compiler_binary_identity: String   // sha256 of current_exe; absent => manifest INVALID
    fixture_identity        : String   // hash of the exact input bytes
    lowering_authority      : LoweringAuthority
    stage_anchors           : Vec<ArtifactAnchor>   // >= 1
    pass_manager            : PassManagerState
    determinism             : DeterminismEvidence    // measured, not asserted
}
```

**Validation rules (a manifest failing any of these is INVALID, not emitted).**

| Rule | Rejects |
|---|---|
| V1 | any `binary_identity` that is empty or absent — **replaces the `"unknown"` fallback** |
| V2 | any field equal to `"unknown"` |
| V3 | `fixture_identity` equal to the MD5 of the empty string, **or** an empty fixture — *this is the direct, mechanical closure of the `d41d8cd9…` hole* |
| V4 | `stage_anchors` empty |
| V5 | `stage_anchors` not covering both `Mir` and at least one of `MirOpt` / `LlvmIr` when the pipeline claims optimizer execution |
| V6 | `source_identity` lacking a content digest (see §4.5) |
| V7 | `determinism` not backed by an actual run count |

**Explicitly forbidden (order §3-P1-C):** no field may be a guessed, inferred, defaulted, or hardcoded value. The `"18.1.0"` literal at `build_fingerprint.rs:82` and the `"debug"`/`"O0"`/`"1.0"` literals are all instances of what V1-V7 exist to prevent.

**Two manifests, one schema.** `determinism.json` and `compiler_build.json` must serialize the **same** schema, or the schema must be a superset carrying both. Today they carry different structs with **mutually contradictory** `optimization` values.

### 4.4 P1-D — Evidence-stage labeling

**Requirement.**

```
enum EvidenceStage { Mir, MirOpt, LlvmIr }
```

- `MIR-opt` becomes representable. `certification::Stage` is a *comparison* axis and is **not** reused; extending it would conflate two different concerns.
- **The label is minted by the producing stage.** An `ArtifactAnchor` can only be created by the function that produces that stage's body.
- **stdout emission is driven by the anchor**, via a single `emit(anchor, body)` entry point that prints the stage token from the enum. Hand-written headers are removed.
- The stage token is emitted on **its own machine-readable line** so a consumer parses a token, not prose.

**Direct consequences, both mandatory:**

1. `main.rs:910` must no longer print LLVM IR under `--- كود MIR IR ---`. Under this contract, the body at `:911` is `LlvmIr` and must be emitted as such.
2. The duplicate emission at `:917-927` must be resolved: **one** artifact, **one** anchor, **one** emission. Emitting the same body twice under two stage labels is exactly the confusion INV-E4 must exclude.

**PassManager state.** `PassManagerState` records `{ entry_point, run_count, pipeline_stage, last_pass }`. Because `run_count` is incremented only in `run_pass` (`manager.rs:139`) and not in `run_pipeline` (`manager.rs:49`), **`entry_point` is mandatory** — otherwise a `run_pipeline` path would falsely report "never optimized".

---

## 5. Evidence invariants

| ID | Invariant | Closes defect | How it is checked — never by label |
|---|---|---|---|
| **INV-E1** | An artifact produced by `ast_to_mir` cannot truthfully carry `lowering_authority = ArenaToMir`. | D1 | Non-constructible enum + nonce; and witness re-derivation (§4.0) hashes the artifact against both pipelines. |
| **INV-E2** | Every certification record identifies its actual evidence stage **and** its actual PassManager state. | D4, optimizer asymmetry | Anchor carries `EvidenceStage` + `PassManagerState` minted at the producing site; manifest validation V5. |
| **INV-E3** | An empty, `unknown`-bearing, or fixture-less manifest is **not valid provenance** and is not emitted. | D3 | V1-V4 enforced at construction; the `d41d8cd9…` case is rejected by V3. |
| **INV-E4** | MIR, MIR-opt and LLVM-IR artifacts are distinguishable without stdout conventions. | D4 | `EvidenceStage` enum + per-anchor token; verified by content, not by parsing headers. |
| **INV-E5** | No metadata silently upgrades historical, inferred, or asserted provenance into authoritative provenance. | D3 | `determinism` must be **measured** (V7); `source_identity` must carry a content digest (§4.5); `git_commit` alone is insufficient. |
| **INV-E6** *(added)* | Arena identity is observable on both sides of the lowering→codegen boundary, so OBS-1 is machine-detectable. | OBS-1 | `arena_lowering_id` vs `arena_codegen_id` comparison. **Detection only — no fix authorized.** |

### §4.5 Source identity — required by INV-E5

`git_commit_hash()` (`build_fingerprint.rs:56-66`) runs `git rev-parse HEAD` **in the current working directory** and returns `"unknown"` on failure. Two independent weaknesses:

1. In a **dirty** tree it reports the committed HEAD while the compiled sources differ. On this machine that gap is currently **92 entries / 55 files / +17,633 −11,136** — a very large divergence reported as a clean commit id.
2. It depends on `git` being present and on cwd being a repository.

**Requirement.** `SourceIdentity` must carry, in addition to the commit: a **content digest of the source files actually compiled**, plus a **clean/dirty state**. A commit id alone is insufficient provenance and may not be the sole source field.

---

## 6. Falsification requirements (order §5)

Each invariant requires a negative control that **fails for the intended reason**. Full protocol in the companion evidence plan; the mandatory set:

| ID | Control | Must demonstrate |
|---|---|---|
| **NC-1** | Feed an `ast_to_mir` artifact to an `ArenaToMir`-only authority check. | Rejected — and rejected because of the **witness hash mismatch**, not because a label said so. |
| **NC-2** | Run `collect_fingerprint`-equivalent on `ast_to_mir` output. | Authority is `AstToMir`. Any path yielding `ArenaToMir` is a **hard failure**, not a warning. |
| **NC-3** | `--build-fingerprint /nonexistent.sha`. | **No** `compiler_build.json` written; non-zero exit; diagnostic naming the unreadable path. Closes `d41d8cd9…`. |
| **NC-4** | Present MIR, MIR-opt and LLVM-IR artifacts to a consumer. | All three classified correctly **with stdout suppressed**. |
| **NC-5** | Force the `LlvmIr` body through the MIR emission path. | **Impossible by construction**; a forced attempt is a compile error or a hard rejection. |
| **NC-6** | Manifest with `binary_identity = "unknown"`, and one with `fixture_identity = d41d8cd9…`. | Both **rejected** by V1/V3. |
| **NC-7** | Self-consistent wrong artifact: manifest claims `ArenaToMir`, body is `ast_to_mir` output. | Witness re-derivation **catches it**. This is the analogue of F7's N6 and is mandatory. |
| **NC-8** | Compare `arena_lowering_id` vs `arena_codegen_id` on the three divergent paths. | Divergence **observed and reported**. Detection only; no repair. |
| **NC-9** | `git rev-parse HEAD` run from a tree with a known local modification. | Manifest reports **dirty + content digest ≠ committed digest**, not a clean-looking commit. |

**Anti-vacuity rule.** A negative control that passes because the expected value was derived from the same (possibly wrong) artifact is **void**. Each control's oracle must be independent of the code under test.

---

## 7. Explicitly out of scope (order §6)

Not authorized, not to be touched, not to be "improved" in passing:

compiler semantics · M1 lowering changes · ownership · NLL · DROP · field-name normalization · `%%` · `if_else` · unrelated test infrastructure · `ast_to_mir` removal or deprecation · `ArenaToMir` / `PassManager` behavior · golden regeneration · `M1-R2.patch` · the historical M1 candidate · B1-F7 · Driver Reachability · M1 closure · Integration Sweep.

**Also out of scope, by this contract's own logic:** correcting the OBS-1 arena divergence. The anchor must *expose* it. Fixing it is a semantic change requiring a separate order.

---

## 8. Answer to the acceptance question (order §8)

> *"Given an arbitrary evidence artifact, how does the verifier prove which lowering authority produced it, which compiler stage produced it, and which exact source/binary identity produced it?"*

**Answer — in this order, none of it by label:**

1. **Which lowering authority?** By **content-addressed witness re-derivation**. The verifier re-runs the `ast_to_mir` pipeline and the `ArenaToMir` pipeline over the same fixture and compares each witness's artifact hash to the presented artifact. The artifact matches exactly one. The anchor's `lowering_authority` and `lowering_instance_nonce` are then checked for *consistency* with that result — a mismatch is itself a failure. **A label alone can never produce a PASS**, because the hash comparison is the decision.
2. **Which compiler stage?** By `EvidenceStage` carried on the anchor, cross-checked against the artifact body: a `MirOpt` body must differ from its `Mir` preimage by the recorded pass set, and a `LlvmIr` body must satisfy LLVM IR syntax. A body that does not match its declared stage is rejected. Classification is therefore **body-driven**, with the enum as the assertion.
3. **Which source/binary identity?** `compiler_binary_identity` is a hash of the **running executable** — recomputable by the verifier from `current_exe`, so a mismatch is detectable. `source_identity` carries a **content digest of the compiled sources plus a clean/dirty flag**, so a dirty tree cannot masquerade as a clean commit.

**If any of the three answers required a human-readable label, a naming convention, or inference from stdout, this contract would be NOT ACCEPTED.** As written, none does: `run_count` (`:220`) and `current_exe` (`:86`) are real machine values, `generate_ir_from_mir` and the two lowering entry points are real chokepoints, and the decisive step is a hash comparison rather than a string.

---

## 9. Acceptance criteria for the design

| # | Criterion | Met by |
|---|---|---|
| A1 | `pipeline` is derived from the lowering call, not a literal | §4.1 |
| A2 | Authority is provable without reading a label | §4.0 layer 2, §8 |
| A3 | One manifest schema; two divergent structs converge | §4.3 |
| A4 | No guessed/defaulted/`"unknown"` field can reach an emitted manifest | V1-V7 |
| A5 | `d41d8cd9…` is structurally impossible | V3 + NC-3 |
| A6 | MIR, MIR-opt and LLVM IR are separable with stdout suppressed | §4.4 + NC-4 |
| A7 | The `--- كود MIR IR ---` false label and the duplicate emission are removed | §4.4 |
| A8 | PassManager state is measured, with `entry_point` recorded | §4.4 |
| A9 | OBS-1 is machine-detectable, with no fix attempted | INV-E6 + NC-8 |
| A10 | Implementation is bound to a clean worktree at `7d0ac19` | §1.2 IMP-0 |

---

> **Status: DRAFT — awaiting review. No implementation performed. No source modified. No build run.**
> Next action is contract review, then evidence-plan review. **Not** F7-I1, **not** an Integration Sweep, **not** an M1 Closure Review.
> Historical M1 baseline: **PERMANENTLY UNAVAILABLE**. This track does not change that.