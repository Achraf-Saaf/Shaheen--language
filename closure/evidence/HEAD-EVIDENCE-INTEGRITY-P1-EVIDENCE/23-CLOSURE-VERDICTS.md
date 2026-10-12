# HEAD-EVIDENCE-INTEGRITY-P1 — CLOSURE REVIEW VERDICTS

Worktree: `A:\wtd.worktrees\p1_exec` (detached)
HEAD: `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`
TREE: `85ea4dc27eb15c824a8ca1b4329916087672bb1b`

No implementation was performed during this review. Nothing in the worktree was
modified. Every item below is backed by a named observation.

---

## Summary table

| Gate | Subject | Verdict |
|---|---|---|
| CR-1 | V1 `binary_identity().unwrap_or_default()` | **FAIL** — rule correct, enforcement incomplete |
| CR-2 | BOM-only gap | **FAIL** — accepted limitation is not permissible while the family is open |
| CR-3 | Final scope / diff audit | PASS |
| CR-4 | Historical boundary integrity | PASS (qualified — see §CR-4) |
| CR-5 | Control evidence audit NC-1…NC-8 | PASS |
| CR-6 | Stage / optimizer audit | PASS (caveat disclosed) |
| CR-7 | Manifest integrity audit | **FAIL** — enforcement clause |
| CR-8 | Regression evidence | PASS |
| CR-9 | Resource-safety regression | PASS |
| CR-10 | Acceptance matrix | **FAIL** — A4, A5 unsatisfied |
| CR-11 | Final deliverable | PASS |
| CR-12 | Closure decision | **P1 = OPEN** |

---

## CR-1 — V1 `binary_identity().unwrap_or_default()` → **FAIL**

`determinism.rs:194` and `:245` bind:

```rust
let binary = crate::evidence_provenance::binary_identity().unwrap_or_default();
```

`unwrap_or_default()` on `Result<String, String>` yields `""`. That value feeds
both every anchor's `binary_identity` and the manifest's
`compiler_binary_identity`.

Answering the four questions mechanically:

1. **Can it execute on a P1 evidence-generation path?** Yes. `determinism.rs` is
   a P1-wired production path; its manifest is serialized to
   `compiler_build.json`.
2. **Can its result enter an `EvidenceManifest`?** Yes — confirmed in the real
   emitted document, which carries both `compiler_binary_identity` and a
   per-anchor `binary_identity`.
3. **Can `unwrap_or_default()` produce a value accepted as valid provenance?**
   The value `""` is **not** accepted by any rule. V1 rejects it, pinned by an
   existing passing control:
   `p1_evidence_controls.rs:337-341` sets
   `b.compiler_binary_identity = String::new()` and asserts the error contains
   `ManifestViolation::MissingBinaryIdentity`.
4. **Does V1 reject the resulting manifest before evidence can be accepted?**
   **On one path yes; on the other, no.** `main.rs:212` calls `validate()` and
   hard-exits 1. The `--reproducible-check` path (`main.rs:241-303`) calls
   `build_fingerprint::collect_fingerprint()` and writes the file with **no
   `validate()` call anywhere on that path**.

Classification, in the order's vocabulary: **reachable + rejected at the rule
level, but not enforced at the emission point on one of two paths.** That is not
"unreachable", and it is not "the rule is missing" — V1 is implemented and
proven. It is enforcement incompleteness.

Observed consequence of the same gap, in the same file, at `main.rs:250`:

| argv | exit | `evidence.fixture_identity` |
|---|---|---|
| `--reproducible-check --iterations 2 <valid.sha>` | 0 | `d41d8cd98f00b204e9800998ecf8427e` (**V3 forbids**) |
| `--reproducible-check <valid.sha>` | 0 | `5ed4a2c58dcdbafdcf8f26be2db3ba8d` |
| `--reproducible-check` (no file) | 0 | `4af73cbbdef96785686d9bbdb113c671` |

Root cause of that particular value: `main.rs:249` selects the source path with
`raw_args.iter().skip(1).find(|a| !a.starts_with("--"))`, which picks the
`--iterations` **value** `"2"` instead of the file. `read_to_string("2")` fails
and `unwrap_or_default()` yields `""`. Removing only `--iterations 2` changes the
identity to the file's true digest — a differential, not an inference.

**Fair attribution.** That arg-shadowing bug is **pre-existing at HEAD**
(`HEAD:wtd/src/main.rs:213` is the identical line). P1 did not introduce it.
But HEAD had *no manifest validation gate at all* and tracked neither
`evidence_provenance.rs` nor `evidence_witness.rs`. P1 introduced V1–V7 and the
"do not publish what validation rejects" idiom, then applied it to **one** of the
two emission paths. The pre-existing bug is what made the gap reachable with one
ordinary command line; it is not an excuse for it.

**Additional latent finding (not independently reachable today):** V1 validates
only the manifest-level `compiler_binary_identity`. It never validates each
anchor's `binary_identity`. In production both come from the same
`OnceLock`-memoized call, so they cannot currently diverge — but V1 would not
catch it if a future caller populated them separately.

---

## CR-2 — BOM-only gap → **FAIL**

Required record:

| field | value |
|---|---|
| gap | A 3-byte BOM-only file (`EF BB BF`) is accepted as a legitimate fixture and produces full evidence. |
| affected artifact | `compiler_build.json` via `--build-fingerprint` |
| affected invariant | none of V1–V7 |
| affected acceptance item | none directly |
| mechanical consequence | exit 0, document emitted, `fixture_identity = ecaa88f7fa0bf610a5a26cf545dcd3aa` |
| closure disposition | **not** an acceptable limitation while the emission path is ungated |

On its own merits the BOM-only case is a representation gap, not an acceptance
violation: `ecaa88f7…` is the *genuine* MD5 of three real bytes, so no V-rule
fires, and V3 correctly does not fire on it.

But it cannot be recorded as "an accepted explicit limitation", because the same
emission path was observed publishing a **V3-rejected** document for *every*
input, including inputs that do not exist. Classifying a member of an open family
as acceptable while the family is demonstrably live would be exactly the kind of
quiet downgrade this track exists to prevent.

---

## CR-3 — Final scope / diff audit → **PASS**

Full detail in `21-CLOSURE-SCOPE-AND-BOUNDARY-AUDIT.txt`. Summary:

- `git status --short` → exactly **14 entries** (8 modified, 6 untracked).
- `git diff --check` → **exit 0**, no whitespace errors, no conflict markers.
- All 14 files classified **P1-authorized**. **Unexpected files: none.**
- Every changed file is `.rs`. Docs/JSON/TOML/patch touched: **0**.
- All **72** deleted lines individually accounted for; none alters compiler
  behaviour.
- `tests/p1_probe.rs` **deleted**, never tracked, 0 matches on disk.
- The one structural insertion — an extra `generate_ir_from_mir` call in
  `determinism.rs` for the pre-PassManager artifact — was verified to leave the
  original post-PassManager artifact untouched (arena still created after the
  passes, identical arguments; the new call takes `&mir_functions` immutably).

**Disclosure:** one closure probe of mine deleted the tracked file
`wtd/compiler_build.json` while clearing a write target. It was restored with
`git checkout --` and verified byte-identical to HEAD
(`be6753949b2cd268e65b5b0a88c2ec45949076cf` on both sides). Reported rather than
silently cleaned, because CR-3's value depends on the porcelain being
trustworthy.

---

## CR-4 — Historical boundary integrity → **PASS** (qualified)

- **M1 goldens unchanged.** `git status --porcelain` over all golden paths →
  empty. Clean vs HEAD for `G-001.sha`…`G-150.sha`, parser/MIR/ownership/LLVM
  goldens, and the golden harness files.
- **M1 candidate not reconstructed.** `llvm_evidence.rs` absent and untracked;
  `mir_to_ir.rs` tracked at HEAD and **not** in the change set.
- **M1-R2.patch — no byte-identity claim is made.** The file does not exist in
  `A:\wtd` or in the P1 worktree (recursive search, `target/` excluded,
  `NOT FOUND`). Absence is not offered as proof. What is provable: P1
  introduced no file with that name, touched **no** `.patch` file at all, and
  referenced no M1 decision record for modification. No comparison was made
  against the unavailable M1 candidate as though it were a valid baseline.

---

## CR-5 — Control evidence audit → **PASS**

Verified in `00-p1_control_ledger.log` (61,055 B) and the §11 records.

- **NC-7 preserved exactly as required:**
  ```
  validate() = structurally valid      (the forged manifest PASSED validation)
  verify()   = RejectAuthorityForgery { claimed: ArenaToMir, observed: AstToMir }
  ```
  Ledger lines 202–207. The forged manifest was genuine `ast_to_mir` evidence
  with **only** `anchor.authority` mutated. This remains the decisive two-layer
  proof.
- **Positive production control**, ledger lines 253–257 — passed on
  `artifact_hash == witness_hash`, per anchor, not on the label:
  ```
  MIR      opt=not-applicable    artifact_hash==witness_hash=true  Pass
  MIR-OPT  opt=not-applicable    artifact_hash==witness_hash=true  Pass
  LLVM-IR  opt=pre-passmanager   artifact_hash==witness_hash=true  Pass
  LLVM-IR  opt=post-passmanager  artifact_hash==witness_hash=true  Pass
  ```
  with distinct digests `27b9acfd…`, `09512474…`, `b643aa0a…`, `2cdca92a…`.
- **N1→NC-1** `RejectBodyDigestMismatch { claimed: "27b9acfd…", actual: "74285d1b…" }`
- **N2→NC-2**, **N4→NC-4**, **N5→NC-5** `RejectBodyDigestMismatch { claimed: "74285d1b…", actual: "781169e7…" }`
- **N3→NC-3**, **N6→NC-6** "validate() rejects both" (vacuous-manifest hole)
- **NC-8** `HeadFaithful arena: lowering=70 codegen=Some(71) diverged=true` /
  `Canonical arena: lowering=81 codegen=Some(81) diverged=false`
- Ledger line 614: "LEDGER COMPLETE — no row's expected verdict differed from its
  actual verdict."

Verdicts were read as actual verdict objects, not as test names or counts.

---

## CR-6 — Stage / optimizer audit → **PASS** (caveat disclosed)

From the real emitted document (`20-CLOSURE-EMISSION-GATE-MATRIX.txt` §2), four
anchors:

| # | stage | `llvm_optimizer_state` | artifact_bytes | arena codegen_id |
|---|---|---|---|---|
| 0 | `Mir` | `null` | 2 | 3 |
| 1 | `MirOpt` | `null` | 2 | 3 |
| 2 | `LlvmIr` | `PrePassManager` | 3463 | 3 |
| 3 | `LlvmIr` | `PostPassManager` | 3463 | **4** |

- MIR / MIR-opt / LLVM-IR are mechanically distinct enum values, and the anchor
  for `Mir` carries `pass_manager.entry_point = "NotInvoked"`, `run_count = 0`
  while `MirOpt` carries `RunPass`, `run_count = 6`, `last_pass = "licm"`.
- Absent stages are represented **explicitly** as `null`, never substituted with
  another stage's digest.
- Pre- and post-PassManager are separate anchors with separate arena identities.
- **Caveat:** on that degenerate 2-byte input the pre and post LLVM digests
  coincide (`873ae158…`), because the six passes are a measured no-op. Digest
  alone therefore does not separate them for such a fixture; the optimizer-state
  label and the arena `codegen_id` do. On the control fixture the digests are
  distinct (`b643aa0a…` vs `2cdca92a…`).

---

## CR-7 — Manifest integrity audit → **FAIL**

| requirement | result | basis |
|---|---|---|
| manifest non-empty | **PASS** | 5,784 B, 6 top-level keys, 4 anchors |
| required provenance fields present | **PASS** | binary identity, source{commit,tree,content_digest,working_tree_clean}, per-anchor arena/pass_manager/authority |
| `"unknown"` fallback accepted | **PASS (refused)** | V2; `p1_evidence_controls.rs:329` refuses `"unknown"` |
| authority mechanically sourced | **PASS** | NC-7 |
| optimizer state explicit | **PASS** | 4 anchors carry explicit states or explicit `null` |
| arena identity explicit | **PASS** | per-anchor `arena{lowering_id, codegen_id}` |
| SHA-256 witness digest present | **PASS (by design)** | witness re-derivation is Layer 2 and computed at verify time, not carried in the manifest; anchors carry `artifact_hash` |
| labels alone cannot establish acceptance | **PASS** | NC-7: label forged, re-derivation rejected |
| **no guessed/defaulted field reaches an emitted manifest** | **FAIL** | `fixture_identity = d41d8cd98f00b204e9800998ecf8427e`, produced by `unwrap_or_default()`, emitted with exit 0 |

The failure is the last row: A4's own wording.

---

## CR-8 — Regression evidence → **PASS**

```
120 suites
0 failures
0 panics
0 abort signatures
exit 0
```

Recorded in `16-TEST-FULL-REGRESSION-AFTER-FIX-J2.log`, run after `cargo clean`
as `cargo test --offline --locked -j 2 --message-format short` (21 min).

`-j 2` is recorded as an **execution/environment constraint**: the default
`-j 12` fails on truncated dependency artifacts in this environment. It is not a
compiler defect and is not characterized as one.

---

## CR-9 — Resource-safety regression → **PASS**

```
old:  fs::read  +  one-shot SHA-256   ->  265,704,516 B peak allocation
      (2 x 132,852,258 B = twice the test image size)
new:  incremental streaming SHA-256 (1 MiB chunks)
      + OnceLock memoization           ->  bounded memory
```

- Independent whole-file digest confirms the streamed digest is unchanged.
- **8/8** repeated runs stable.
- Root cause and corrected prior characterization (it was previously mislabeled
  "a cargo/Windows process-handling quirk"; it was a real defect in P1's own
  harness) in `15-BINARY-IDENTITY-ALLOCATION.txt`.

---

## CR-10 — Acceptance matrix → **FAIL**

**Scope note, flagged rather than fabricated:** CR-10 requests a matrix over
`A … O` (15 letters). The contract defines exactly **ten** criteria, `A1`…`A10`
(`HEAD-EVIDENCE-INTEGRITY-P1-CONTRACT.md` §9). No `A…O` set of 15 exists in any
P1 document. The matrix below therefore covers the criteria that actually exist.
The five additional slots are reported as **not defined**, not invented.

| # | criterion | evidence reference | result |
|---|---|---|---|
| A1 | `pipeline` derived from the lowering call, not a literal | `12-FINGERPRINT-JSON-VALIDATION.txt`; hardcoded `"arena"` removed; value derives from anchors | PASS |
| A2 | Authority provable without reading a label | `02-NC7-AUTHORITY-FORGERY.txt`; ledger 202-207 | PASS |
| A3 | One manifest schema; two divergent structs converge | `11b-FINGERPRINT-JSON-RAW.json`, single `schema_version: p1-evidence-1` | PASS |
| A4 | No guessed/defaulted/`"unknown"` field can reach an emitted manifest | **counter-observation**: `d41d8cd9…` reached `compiler_build.json`, exit 0 | **FAIL** |
| A5 | `d41d8cd9…` is structurally impossible | V3 implemented + NC-3 passes, but the value was emitted on the ungated path | **FAIL** |
| A6 | MIR / MIR-opt / LLVM-IR separable with stdout suppressed | `06-STAGE-SEPARATION.txt`; NC-4; 4 distinct anchors | PASS |
| A7 | The `--- كود MIR IR ---` false label and duplicate emission removed | deletion of the heading block recorded in CR-3 §5(b) | PASS |
| A8 | PassManager state measured, `entry_point` recorded | anchors 0/1: `NotInvoked`/run 0 vs `RunPass`/run 6/`licm`; NC-5 | PASS |
| A9 | OBS-1 machine-detectable, no fix attempted | `05-NC8-OBS1.txt`; ledger 438-446 `diverged=true` on HeadFaithful | PASS |
| A10 | Implementation bound to a clean worktree at `7d0ac19` | `00-EXECUTION-ENVIRONMENT.txt`; `02b-PORCELAIN-WORKTREE.txt`; CR-3 | PASS |
| — | (5 further letters requested by CR-10) | not defined in the contract | n/a |

**No item is marked satisfied from design text.** A1–A3 and A6–A10 are each
tied to a named captured artifact or ledger verdict. A4 and A5 are marked FAIL
because of an observation that contradicts them.

---

## CR-11 — Final deliverable → **PASS**

- `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-IMPLEMENTATION-REPORT.md` —
  contains all 18 required items: baseline; clean-worktree proof; modified-file
  scope; provenance model; authority derivation; stage identity; optimizer state;
  arena identity; witness re-derivation; positive control; N1–N6; NC-7; NC-8 /
  OBS-1; regression; OOM correction; limitations and exclusions; A1–A10 matrix;
  final closure state.
- `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-EVIDENCE/` — final closure
  evidence, extended with `20-`, `21-` and this file.

---

## CR-12 — Closure decision

```
P1 = OPEN
```

Failed closure criteria, named exactly:

1. **A4** — a defaulted provenance field reached an emitted manifest.
2. **A5** — `d41d8cd98f00b204e9800998ecf8427e` is not structurally impossible.
3. Therefore **CR-1**, **CR-2**, **CR-7** (enforcement clause) and **CR-10**.

Not repaired here, per the review boundary. For authorization only — **not
applied**:

- The primary correction is to gate the second emission path. After
  `--reproducible-check` collects `baseline`, call `baseline.evidence.validate()`
  and exit 1 on `Err`, surfacing `obs1_findings()` the way `--build-fingerprint`
  already does. Enforcement completeness, not rule content, is what failed.
- Fixing the `main.rs:249` arg shadowing alone is **insufficient and
  misleading**: it would remove the observed trigger while leaving the ungated
  path intact, converting a live violation into a latent one.
- Closing CR-1's latent sub-finding — V1 ignoring per-anchor `binary_identity` —
  is hardening, currently unreachable, and may be deferred with disclosure.

```
OPEN
  ↓
STOP
```

Historical M1 status is unchanged: **PERMANENTLY UNAVAILABLE**. M1 Closure
Review, Integration Sweep, M2 and M3 all remain LOCKED and were not started.