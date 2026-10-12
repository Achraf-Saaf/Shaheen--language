# HEAD-EVIDENCE-INTEGRITY-P1 — IMPLEMENTATION REPORT

**Track:** `HEAD-EVIDENCE-INTEGRITY-P1`
**Status:** P1 **implemented and executed**, and **Closure Review completed**.
**Closure state: `P1 = OPEN`.** Acceptance items **A4** and **A5** are falsified
by observation. Nothing committed, no source changed during Closure Review.
Full verdict table: **§14** and `23-CLOSURE-VERDICTS.md`.
**Date:** 2026-10-01
**Execution worktree:** `A:\wtd.worktrees\p1_exec` (detached, clean at start)
**HEAD:** `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`
**TREE:** `85ea4dc27eb15c824a8ca1b4329916087672bb1b`
**Evidence bundle:** `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-EVIDENCE/`

---

## 1. Outcome summary

> **CLOSURE REVIEW VERDICT — `P1 = OPEN`.**
> The implementation itself succeeded and its decisive gate holds: NC-7 still
> rejects authority forgery, and the positive production control still passes on
> `artifact_hash == witness_hash`. But Closure Review produced a **new
> observation that contradicts two acceptance items**.
>
> `shahin --reproducible-check` — one of the two paths that emit evidence —
> carries **no `validate()` gate at all**. Running it with an ordinary command
> line emitted a `compiler_build.json` whose
> `evidence.fixture_identity` was `d41d8cd98f00b204e9800998ecf8427e`: the MD5 of
> the empty string, produced by `unwrap_or_default()`, which **rule V3 exists
> specifically to forbid** — with **exit code 0**.
>
> Consequently:
> * **A4 fails** — a defaulted provenance field reached an emitted manifest.
> * **A5 fails** — `d41d8cd9…` is not structurally impossible.
> * **CR-1, CR-2, CR-7 (enforcement clause) and CR-10 fail.**
>
> The rule set is sound. What failed is **enforcement completeness**: P1 gated
> one emission path and not the other. See **§14**.

The four HEAD-grounded evidence/provenance defects are repaired, and the decisive
gate **NC-7 rejects authority forgery**. OBS-1 is **detected and reported, never
repaired**. One positive production control **passes** in the clean HEAD worktree.

| | Result | Evidence |
|---|---|---|
| NC-7 — forged authority (`manifest=ArenaToMir`, body from `ast_to_mir`) | **REJECTED** (`claimed=ArenaToMir observed=AstToMir`) | `02-NC7-AUTHORITY-FORGERY.txt`, `07-NC7-DECISIVE-GATE.txt` |
| Positive production control | **PASSED** on `artifact_hash == witness_hash` | `03-POSITIVE-PRODUCTION-CONTROL.txt`, `11`, `12` |
| N1–N6 (≡ NC-1…NC-6) | all as contracted, verdict class recorded per control | `04-N1-N6.txt` |
| NC-8 — OBS-1 observable | observable, not repaired | `05-NC8-OBS1.txt` |
| V4/V5, order §4, order §8 | pass | `04-N1-N6.txt`, `06-STAGE-SEPARATION.txt`, `07-OPTIMIZER-SEPARATION.txt` |
| Decisive control suite | **14/14, exit 0**, 8/8 consecutive repeats | `01-CONTROL-SUITE-RESULT.txt`, `15` |
| Full regression | **120 suites, 0 failed**, 0 panics, 0 aborts | `16-TEST-FULL-REGRESSION-AFTER-FIX-J2.log` |
| Build | **exit 0**, 0 warnings in P1-authored files | `17-BUILD-AFTER-CLEAN.txt` |

**One blocking defect was found and fixed during this pass.** The order §2
decisive command aborted nondeterministically with a 265 MB allocation failure
(`0xc0000409`). It was **my own bug**, not a compiler defect and not the
"cargo/Windows quirk" I first mislabelled it: `binary_identity()` slurped the
entire 132 MB running image to compute a digest, twice over. Root-caused from the
size of the failed allocation alone, fixed by streaming + memoizing, and pinned by
a new control. Full analysis in **§8 finding 5** and `15-BINARY-IDENTITY-ALLOCATION.txt`.

**Honest caveats carried forward:** acceptance items A1–A9 were *design claims*
until the controls ran — they are now backed by executed oracles. One residual
gap (§7) is measured, disclosed, and deliberately **not** closed. And the full
regression requires `-j 2` on this 16 GB machine; that is an environment limit,
disclosed in §11 rather than hidden.

---

## 2. IMP-0 — execution environment

Implemented in a **new clean detached worktree**, not the dirty live tree. The
live tree's 216 porcelain entries are not evidence and were not touched.

- `HEAD` = `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` ✓ matches
- `TREE` = `85ea4dc27eb15c824a8ca1b4329916087672bb1b` ✓ matches
- porcelain empty at start (1620/1653 files updated, verified blob OIDs for
  `main.rs`, `mir_to_ir.rs`, `determinism.rs`, `certification.rs` against the
  main repo's HEAD)
- No modified `main.rs`, `mir_to_ir.rs` or any source was copied from the dirty
  tree.

Build environment, discovered rather than assumed:

- default toolchain is `x86_64-pc-windows-gnu`; `gcc.exe`/`dlltool.exe` absent
  → fixed by prepending `C:\msys64\mingw64\bin` to `PATH`
- `CARGO_NET_OFFLINE=true`; `cargo fetch --locked --offline` needs
  `--target x86_64-pc-windows-msvc` (bare `--offline` fails on `linux-raw-sys`,
  an all-platform dependency)
- `core.autocrlf=true`: worktree bytes are CRLF on disk, so extractions were
  verified with `git hash-object --no-filters <file>` vs `git rev-parse HEAD:<path>`

Recorded: `00-EXECUTION-ENVIRONMENT.txt`.

---

## 3. The two-layer design

The order's core requirement is that authority cannot be established by a
manually supplied string. Two layers, with different jobs:

**Layer 1 — anchor (claim).** `ArtifactAnchor` records what a run *says*: stage,
authority, arena identity, PassManager state, SHA-256 of the body, binary and
source identity. Minted by `ArtifactAnchor::mint`.

**Layer 2 — witness re-derivation (proof).** `evidence_witness::verify` ignores
the anchor's authority claim as an oracle and **re-derives** the artifact from
the fixture through both lowering authorities, then compares content hashes:

```
artifact hash == witness hash   → authority established
mismatch                        → RejectAuthorityForgery
```

Labels are cross-checks. Hashes are the authority. This is why NC-7 cannot pass:
a forged manifest is structurally perfect, and structural validation says so
(see §4, step 3).

### SHA-256 implemented inline

No `sha2` crate is available offline. SHA-256 is implemented in
`evidence_provenance.rs` with a known-answer self-test
(`sha256_selftest()`), called before any manifest is built. The codebase's
existing MD5 was deliberately **not** reused for identity digests — issuing MD5
identity digests inside an evidence-integrity track would be self-undermining.
Historical MD5 fields are preserved bit-for-bit for golden compatibility and are
labelled as such.

---

## 4. The decisive gate — NC-7

`07-NC7-DECISIVE-GATE.txt`, and in isolation as
`wtd/tests/p1_nc7_named_control.rs`.

```
NC-7 GATE: REJECTED — claimed=ArenaToMir observed=AstToMir
```

Per order §12: this means the **verifier rejected the forgery**, not that the
forged input was accepted. The verdict above was re-observed *after* the finding-5
fix, from the literal test output rather than inferred from a green suite.

Four steps, each guarding against a vacuous pass:

1. **Genuine `ast_to_mir` evidence.** Body is real `ast_to_mir` output,
   established by re-derivation, not by reading a label.
2. **Honest manifest must ACCEPT its own body first.** Without this, the
   rejection in step 4 could be caused by an unrelated defect and NC-7 would
   prove nothing.
3. **Forge ONLY the authority label.** Digest, stage, binary identity, source
   identity, arena identity and PassManager state all stay truthful. The forged
   manifest **remains schema-valid** (`validate() == Ok`) — this is asserted,
   because order §10 requires NC-7 to survive a *valid* forgery.
4. **Rejection, naming the true authority.** `claimed=ArenaToMir`,
   `observed=AstToMir`.

A companion test, `nc7_gate_is_not_satisfied_by_a_merely_invalid_manifest`,
pins that rejection must come from the **witness**, not from a trivially
malformed manifest — otherwise a forgery could be waved off as "obviously
invalid" and never face re-derivation.

**NC-7 rejected. P1 did not fail.**

---

## 5. The four defects, repaired

### D-1 — authority was a label, not an origin

**At HEAD:** authority existed only as a hand-written string (`pipeline: "arena"`
in `build_fingerprint.rs:38`), never derived from the lowering that ran.

**Now:** `attest_lowering()` is called **at the lowering call site**, immediately
*after* the call, and reads an entry counter that the lowering increments itself:

- `ast_to_mir.rs:6541` → `note_ast_to_mir_entry()`
- `arena_to_mir.rs:857` → `note_arena_to_mir_entry()`

Order matters and was found empirically: attesting **before** the call records a
zero count and proves nothing (this was a real failure during implementation —
see §8, finding 2). The counter is process-global and monotonic, and
`PassManagerState` records `run_count` read from `PassManager::run_count()`,
never a declared constant.

`certification.rs`'s two pipelines returned **structurally identical** output
types, which invited treating them as interchangeable. `PipelineProvenance` now
carries authority, nonce, arena identity, PassManager state and module name on
the value itself.

### D-2 — stages were inferred from prose headings

**At HEAD (`main.rs:910-911`):** the banner `--- كود MIR IR ---` wrapped
`generate_ir_from_mir` output — **LLVM bytes labelled as MIR**. A consumer
inferring stage from prose would record MIR evidence holding LLVM content. The
same block then re-emitted the identical `ir_code` under `--- كود LLVM IR ---`
(duplicate emission, `main.rs:917-927`).

**Now:** `emit_stage_body` / `emit_stage_absent` emit machine tokens
(`EVIDENCE_STAGE=MIR|MIR-OPT|LLVM-IR`) with `EVIDENCE_BEGIN`/`EVIDENCE_END`
delimiters and the SHA-256 of exactly the enclosed bytes. Measured in
`13-STAGE-TOKEN-EMISSION.txt`:

- banners matching `^---.*(MIR IR|LLVM IR).*---$`: **0** (HEAD emitted 2)
- `EVIDENCE_BEGIN` = `EVIDENCE_END` = 2, balanced
- two **explicit absence** declarations, each with a reason

Non-existent stages are declared absent, never filled from another stage:
`pre-PassManager LLVM` does not exist on the production path (PassContext holds
`&mut mir_functions`), so it is stated absent rather than back-filled from the
post artifact.

*Disclosed:* two Arabic progress lines still mention "LLVM IR"
(`4c️⃣ جاري تحويل MIR إلى LLVM IR...`). They are numbered progress steps, carry
no `EVIDENCE_*` token, and cannot be mistaken for evidence by a token-keyed
parser. Left in place: rewriting unrelated Arabic progress strings is outside
the evidence/provenance scope lock.

### D-3 — one manifest publishing two optimizer states

**At HEAD:** `determinism.rs` hashed MIR *before* the passes (`mir_hash`, :77) and
generated LLVM IR from the **same vector after** the passes (:104), publishing
both under undifferentiated names.

Established by measurement, not inference (`08-PROBE-MEASUREMENTS.txt` §A):

```
run_count         = 6
pre_hash          = 09054ed6536659a83d583719dec056c8
post_hash         = fd099f23ac80d944cd28bd86e8d4bd23
IN_PLACE_MUTATION = true
```

Structural corroboration: `pass_manager/context.rs:35` holds
`&'a mut Vec<MirFunction>`; `manager.rs:79` takes `&mut PassContext`.

**Now:** four separately-labelled anchors — MIR, MIR-opt, LLVM-pre, LLVM-post.
Measured on the production fixture (`12`): MIR 4501 B → MIR-opt 4386 B (six
passes removed 115 B), LLVM-pre 5777 B → LLVM-post 5726 B; **4 anchors, 4
distinct SHA-256 digests**.

`PassManagerEntryPoint` is a **mandatory** field: `run_count` is incremented only
inside `run_pass` (`manager.rs:139`), never by `run_pipeline` (`manager.rs:49`),
so a `run_pipeline` path would otherwise report "never optimized".

`main.rs:188` `unwrap_or_default()` — a path that could not be read silently
became the empty string, whose MD5 is `d41d8cd9…`, the vacuous-manifest hole.
Now a hard error; measured exit 1 in `09`.

### D-4 — guessed and defaulted provenance

| Field | HEAD | Now |
|---|---|---|
| `pipeline` | literal `"arena"` | derived → `"ast_to_mir"` |
| `optimization` | literal `"O0"` | derived → `passmanager:run_count=6` |
| `llvm_version` | guessed `"18.1.0"` on miss | `Option<String>`; `clang --version` probed; **None** |
| `git_commit` | `"unknown"` on failure | `Option<String>` |
| `binary_hash` | `"unknown"` on failure | `Option<String>` |
| `timestamp` | **local time** suffixed `Z` | real UTC from epoch seconds |

Sentinel scan over the emitted fingerprint: `"unknown"` **False**, `"18.1.0"`
**False**, `"O0"` **False**.

*Correction recorded:* an initial scan flagged `"arena"` as present. That is the
JSON **key** `arena: {...}` of the arena-identity object in all 4 anchors, not
the eliminated hardcoded `pipeline` value. Corrected in
`12-FINGERPRINT-JSON-VALIDATION.txt` rather than left misleading.

---

## 6. OBS-1 — detected and reported, never repaired

The arena relationship is recorded as an observation on every anchor:
lowering instance id vs codegen instance id, via `SemanticArena::instance_id`
(new field + getter + assignment in `new()`, sole struct literal at :379).

- `determinism.rs`: **diverges** — lowers with `semantic`, generates with a
  fresh `type_arena`. 4 anchors report it.
- both `certification.rs` pipelines: **diverge** — same pattern.
- production `main.rs`: **does not diverge** — passes the same `&mut sema` to
  `ArenaToMir::new` (:720), `generate_mir` (:724) and `generate_ir_from_mir`
  (:904). Production is the only arena-correct path.

### A design flaw I introduced and corrected

I initially put the OBS-1 check **inside** `validate()`. That conflated two
different questions: *"is this manifest honest and complete?"* with *"does the
compiler have a defect?"*. Consequence: every manifest built on a diverged path
became permanently unemittable — which is precisely backwards, since the
evidence is what makes the defect visible.

Corrected by splitting:

- `validate()` → schema honesty (V1–V7). A manifest that faithfully records a
  divergence **is** honest, so it validates.
- `obs1_findings()` → the compiler-side defect, reported separately.
- `is_clean()` → gates a clean pass (fails on `determinism.rs`, correctly).

`--build-fingerprint` writes the manifest, prints the OBS-1 warning, and is
explicitly **not** a clean pass. Order §7 requires the mismatch be *represented*
as a failure — not erased, and not laundered into "valid". Both are satisfied.

`determinism.rs` also has a witness with `ArenaPolicy::HeadFaithful` (reproduces
HEAD's fresh-arena behavior, so OBS-1 stays observable) and `ArenaPolicy::Canonical`
(production's shared arena, which order §12 requires for a passing control). The
faithful witness deliberately does **not** "fix" the arena — that would hide the
defect.

---

## 7. Residual gap — measured, disclosed, NOT closed

A file containing **only a UTF-8 BOM** (3 bytes `EF BB BF`) still produces a
manifest. `10-RESIDUAL-GAP-BOM-ONLY.txt`.

`source.trim().is_empty()` does not strip `U+FEFF`, so the guard passes and the
manifest records vacuous digests for a program with no source text:

```
fixture_identity = ecaa88f7fa0bf610a5a26cf545dcd3aa   = md5(EF BB BF)
content_digest    = f1945cd6c19e56b3c1c78943ef5bc18116907a4ca1efc40a57d48ab1db7adfc5
                                                    = sha256(EF BB BF)
```

Independently confirmed by hashing the three bytes directly.

It escapes V3 because `EMPTY_MD5` is the digest of the **empty string**, and
these bytes are not the empty string.

**Not closed, deliberately.** Generalizing V3 to "no lexical content after
BOM/zero-width stripping" changes the validation contract, and order §6 forbids
redefining the rules to make evidence pass. Recorded as an **open item for
Closure Review** rather than silently patched.

Gaps that **are** closed and measured:

| Case | Result |
|---|---|
| 0-byte file | **exit 1**, refused (V3) |
| missing/unreadable path | **exit 1**, refused (no `unwrap_or_default`) |
| literal MD5 `d41d8cd9…` | refused by `validate()` `EmptyFixture` (unit-tested) |
| empty `fixture_identity` string | refused by `validate()` `EmptyFixture` (unit-tested) |

---

## 8. Findings during implementation

Five real problems, each fixed and recorded rather than worked around. Finding 5
was blocking: it aborted the order's decisive command itself.

**1 — MIR-opt failed closed for the wrong reason.** `with_optimizer` was derived
only from `llvm_optimizer_state`, but a MIR-opt anchor carries `None`. Every
MIR-opt anchor re-derived *without* the optimizer, reported the stage absent, and
failed as `Unmatched` — a rejection for a structural reason, not a real one.
Fixed with `EvidenceStage::requires_optimizer()`: MIR-opt is *defined* as
post-optimizer MIR.

**2 — attesting before the lowering call observed nothing.** The entry counter
increments *inside* `generate_mir_from_program`. Attestation now happens
immediately after the call. Caught by asserting `lowering_entry_count > 0`.

**3 — the six passes are a no-op on the control fixture.** Pre- and post-optimizer
LLVM were byte-identical (`922fd647…`). I had asserted their distinctness
unconditionally — that would have been a control passing only on lucky inputs.
Now asserted only that both anchors exist, are non-empty, and carry **different
optimizer-state labels** (which is what §8 actually requires), plus a test that
pins the no-op as a measured fact. On the production fixture the passes do bite
(5777 → 5726 B).

**4 — a claim I made did not hold.** I asserted `ast_to_mir` and `ArenaToMir`
disagreed about which fixtures are valid. It does not: **both reject** my `SRC`
fixture at the semantic stage. My first inference came from reading only the old
pipeline's `mir_errors` without checking the arena pipeline's `semantic_valid`.
Removed and replaced with a test recording what is actually true. Both pipelines
lower `tests/reproducers/nested_struct_literal.sha` fine.

**5 — the decisive command aborted nondeterministically, and it was my bug.**
The order §2 command terminated after 4 of 13 tests:

```
memory allocation of 265704516 bytes failed
p1_evidence_controls-735a678685ccbb89.exe (exit code: 0xc0000409,
STATUS_STACK_BUFFER_OVERRUN)
```

This is **not** a compiler defect and **not** the "cargo/Windows process-handling
quirk" I first reported it as. That earlier characterization was wrong on its own
terms: a process-killing allocation failure is a real defect, and "it passes one
at a time" is exactly how a load-dependent memory bug also looks. It had not been
characterized because it had only ever appeared on the *combined* three-`--test`
invocation, where it was convenient to write off as infrastructure.

Root cause, from the size of the failed request alone:

```
2 × 132,852,258  =  265,704,516   (the test image is exactly 132,852,258 B)
```

`binary_identity()` digests the *running executable*. It read the whole image
with `fs::read` (+132 MB) and then let the one-shot `sha256_hex` allocate a second
full-size padding buffer (+132 MB) — a ~265 MB peak per call. `build_manifest`
calls it once per manifest and the suite builds several per test; under the
default test-threads those ran concurrently and exhausted the commit limit.

Fixed by adding an incremental `Sha256` (peak ~1 MiB, streamed in 1 MiB chunks)
and memoizing the result in a `OnceLock` — the running image cannot change while
the process lives, so re-digesting per manifest was pure waste. **The digest is
unchanged**: `sha256_hex` is now exactly `update` + `finalize`, and the new
control proves it by re-deriving the value through an *independent* whole-file
read that never calls `binary_identity`.

Pinned by a new control, `binary_identity_is_streamed_and_memoized`, which also
loops `binary_identity()` 64 times — a regressed slurp-per-call implementation
aborts on the first iteration, so the failure mode returns as a control failure
instead of a mystery CI abort. `sha256_streaming_selftest()` additionally pins
the streaming hasher to the FIPS-180-4 vectors and cross-checks it against the
one-shot form across lengths 0,1,55,56,57,63,64,65,119,120,128,1000 (every
block- and padding-boundary case), fed in ragged 7-byte chunks.

Verified: 8/8 consecutive clean runs of the decisive command at the default
test-threads setting, then a full clean-tree workspace regression — **120 suites,
0 failed, 0 panics, 0 abort signatures, exit 0**. Detail in
`15-BINARY-IDENTITY-ALLOCATION.txt` and `18-VERIFICATION-SUMMARY-AFTER-FIX.txt`.

Also fixed: `entry_isolation` deltas were contaminated by parallel test threads
(the counters are process-global, correctly, since a production attestation must
count every entry regardless of thread). A delta is only attributable if nothing
else runs concurrently, so derivation is serialized under `DERIVE_LOCK`, with
`--test-threads=1` verified to give identical results.

---

## 9. Control coverage

Order §14's "N1–N6" maps onto the contract's `NC-1…NC-6`; stated explicitly
rather than silently.

| Control | Requirement | Result |
|---|---|---|
| NC-1 / N1 | `ast_to_mir` artifact fails an ArenaToMir-only check | rejected on hash mismatch |
| NC-2 / N2 | authority derived, not declared | entry counter advances for the real pipeline |
| NC-3 / N3 | vacuous manifest rejected (`d41d8cd9…`) | `EmptyFixture` |
| NC-4 / N4 | MIR / MIR-opt / LLVM-IR separable, stdout suppressed | 3 distinct hashes, distinct tokens |
| NC-5 / N5 | wrong-stage body cannot satisfy an anchor | rejected |
| NC-6 / N6 | sentinels and missing binary identity refused | `SentinelValue`, `MissingBinaryIdentity` |
| **NC-7** | **forged authority** | **REJECTED** |
| NC-8 | OBS-1 observable, not repaired | diverges on `HeadFaithful`, clean on `Canonical` |
| V4 / ASM-1 | classification ignores any label | `classify()` takes no manifest and no label argument |
| V5 / ASM-4 | lowering entry points distinct | own counter advances, other stays 0 |
| order §4 | absent stage explicit, never substituted | absence carries a reason |
| order §8 | pre/post LLVM separate | 1 pre anchor, 1 post anchor, `run_count = 6` |
| order §12 | positive production control | **PASSED** |
| finding 5 | `binary_identity` must not buffer the whole image | streamed + memoized; digest independently reproduced; 64-call loop |

**14 tests in `p1_evidence_controls`.** The last row is the finding-5 regression
pin. Nothing was removed, reordered, weakened, or reinterpreted; a reader diffing
against a pre-fix log sees 14 rather than 13 for exactly this reason.

**Non-vacuity discipline.** Every control asserts its own non-degeneracy. N1
asserts the two bodies genuinely differ; N4 asserts all three stage hashes
differ; the positive control asserts `>= 3` anchors verified; the mutation probe
confirms the divergence survives module-name neutralization.

**Module-name trap, neutralized.** `run_old_pipeline` / `run_arena_pipeline`
stamp different module names, so a witness using the natural name would show
*cosmetic* divergence. Both witnesses use one constant (`p1_witness_module`).
After neutralization: both LLVM outputs 5757 B but **different**
(`02501bcf…` vs `b2075284…`), differing at lines 112–157 in substantive SSA
operand numbering (`%5`/`%6` vs `%4`/`%5`). Hash-based attribution is therefore
**non-vacuous and trap-resistant**.

*Honest limit:* this establishes **distinguishability**, not that the difference
is semantically material. Deciding materiality would require repairing
`ArenaToMir` semantics, which the scope lock forbids. No semantic
equivalence claim is made.

---

## 10. Scope compliance

**Done:** SHA-256 + identity counters, stage/authority/arena/optimizer types, the
`EvidenceManifest` schema with V1–V7, token emission, witness re-derivation,
`classification`/`verification`, wiring at `determinism.rs`,
`build_fingerprint.rs`, `main.rs`, `certification.rs`, and the two lowering entry
points.

**Not done, per scope lock:** M1 not reopened; `llvm_evidence.rs` not
recreated; no M1 candidate reconstructed; `M1-R2.patch` and M1 goldens
untouched; `ArenaToMir` semantics not repaired; TypeId/arena identity not
repaired globally; no DBLFREE; Integration Sweep and M1 Closure Review not
started; **no compiler semantics changed to make evidence pass**.

`determinism.rs`'s historical `llvm_ir_hash` value is preserved **bit-for-bit**
for golden compatibility and re-documented: it is a POST-PassManager artifact
despite its name. The old MD5 hash fields are likewise preserved. Goldens
continue to pass (§11).

Three build side-effects unrelated to P1 were reverted to HEAD:
`compiler_build.json`, `compiler_kpi_week1.json`/`.md` (test-run timestamp
bump), `shahin.toml` (CRLF only — `hash-object` confirmed content-identical).

Two temporary probes (`p1_probe.rs`, `p1_mutation_probe.rs`) were deleted after
their measurements were transcribed into `08-PROBE-MEASUREMENTS.txt`.

---

## 11. Verification

Re-verified after the finding-5 fix (`15-BINARY-IDENTITY-ALLOCATION.txt`), from a
fully clean tree (`cargo clean` removed 2982 files / 15.4 GiB, including 123
zero-byte `.rmeta` artifacts truncated by the earlier abort):

```
cargo build --offline --locked --lib -j 3              exit 0, 0 errors
cargo test  --offline --locked -j 2                    120 suites, 0 failed,
                                                        0 panics, 0 abort signatures
                                                        (exit 0, 21 min)
cargo test  --offline --locked --test p1_evidence_controls   14/14 pass
                                     (8/8 consecutive repeats at default threads)
cargo test  --offline --locked --test p1_provenance_assertions   11/11 pass
cargo test  --offline --locked --test p1_nc7_named_control         2/2 pass
                                                            → NC-7 GATE: REJECTED
cargo test  --offline --locked --test p1_control_ledger            1/1 pass
                                                        (order §5 verdict ledger)
```

`DETERMINISM_ITERATIONS` / `DETERMINISM_STRESS_ITERATIONS` were set to 3 to bound
wall-clock (HEAD defaults 20 / 1000). This reduces repetition **count** only;
assertion coverage is unchanged. Noted in `06`.

**`-j 2` is an environment constraint, disclosed not hidden.** At the default
`-j 12` on this 16 GB / 12-core machine, `cargo build --all-targets` fails with
`crate 'lsp_types' required to be available in rlib format, but was not found in
this form` — the signature of rustc being killed mid-write under memory
exhaustion. That is **not** P1-authored code failing; the library alone builds at
`-j 3` (exit 0, 0 errors) and the whole workspace is green at `-j 2`.

**Control count changed 13 → 14.** The added test is the finding-5 regression
pin. No control was removed, reordered, weakened, or reinterpreted.

> A reporting caution learned the hard way: an earlier version of this report
> piped build output through `Select-Object -First N`, which truncated the log
> and *hid* three real errors. The exit status also reads `-1` under that
> pipeline. All verification above captures complete output with the exit status
> read independently.

**Diff:** 8 tracked files, **+542 / −72**; 5 new files, **2296 lines**
(`01-DIFFSTAT-vs-HEAD.txt`, `02-PORCELAIN.txt`, `14-NEW-FILES.txt`). Finding 5
adds further lines to `evidence_provenance.rs` and one test; see
`02b-PORCELAIN-WORKTREE.txt` for the current worktree state.

---

## 12. Closure boundary — STOP

Per the implementation order, the boundary is
**Implementation → Live Evidence → Closure Review → STOP**.

Implementation and Live Evidence are **complete**. This report is the handoff.
**No Closure Review was started**, and M1 remains **PERMANENTLY UNAVAILABLE**
(B1-F7 OPEN/BLOCKED; F7-I1 BLOCKED/ABANDONED; Integration Sweep LOCKED; M2/M3
LOCKED).

**Nothing is committed.** All P1 work is uncommitted in the detached worktree.

### Open item for Closure Review

1. **BOM-only fixture escapes V3** (§7) — measured, disclosed, not closed by
   design. Requires a contract decision, not a code patch.
2. **OBS-1 is reported, not fixed**, on `determinism.rs` and both
   `certification.rs` pipelines. Repair is out of P1 scope by design.
3. **Pre-PassManager LLVM does not exist on the production path**, because
   `PassContext` takes `&mut mir_functions` and overwrites in place. It is
   declared absent. Producing a real pre-state artifact would require cloning
   the MIR before the passes — a semantic change to the optimizer's data flow,
   deferred deliberately.
4. **`determinism.rs:194` uses `binary_identity().unwrap_or_default()`.**
   ~~Recorded, not repaired.~~ **Superseded by Closure Review — this item was
   under-stated here and is now corrected.** It is not merely latent. The rule V1
   that catches its `""` is correct and proven by a passing control, but the
   **`--reproducible-check` emission path never calls `validate()`**, so a
   defaulted value can reach an emitted manifest unchallenged. Closure Review
   demonstrated exactly that using the sibling `unwrap_or_default()` at
   `main.rs:250`. See **§14** and `20-CLOSURE-EMISSION-GATE-MATRIX.txt`.
   **This is the reason P1 is OPEN.**
5. **`cargo build --all-targets` needs `-j ≤ 3` on this 16 GB machine.** At the
   default `-j 12` the build fails on truncated dependency artifacts. Environmental,
   not a source defect; the library builds clean at `-j 3` and the whole workspace
   tests green at `-j 2`.

---

## 13. Evidence index

Order §11 control records (each extracted **verbatim** from the ledger run, never
retyped; every row carries control id / purpose / input mutation / expected
verdict / actual verdict / verdict class):

| File | Contents |
|---|---|
| `01-CONTROL-SUITE-RESULT.txt` | **order §11** — decisive control suite, complete result, exit 0 |
| `02-NC7-AUTHORITY-FORGERY.txt` | **order §11** — NC-7 gate: pre-forge control + forgery rejection |
| `03-POSITIVE-PRODUCTION-CONTROL.txt` | **order §11** — positive production control, per-anchor |
| `04-N1-N6.txt` | **order §11** — N1…N6 (= NC-1…NC-6) with verdict classes |
| `05-NC8-OBS1.txt` | **order §11** — NC-8 arena divergence, observed not repaired |
| `06-STAGE-SEPARATION.txt` | **order §11** — MIR / MIR-OPT / LLVM-IR + explicit absence |
| `07-OPTIMIZER-SEPARATION.txt` | **order §11** — LLVM pre/post PassManager separated |

Implementation and probe evidence:

| File | Contents |
|---|---|
| `00-EXECUTION-ENVIRONMENT.txt` | IMP-0: HEAD, TREE, toolchain, PATH fix, offline flags |
| `00-p1_controls_build.log` | raw decisive-command log (UTF-8, no BOM) |
| `00-p1_nc7_verdict.log` | raw NC-7 log; literal `NC-7 GATE: REJECTED` |
| `00-p1_control_ledger.log` | raw ledger log the §11 records are extracted from |
| `00-p1_provenance.log` | raw production-provenance log |
| `01-DIFFSTAT-vs-HEAD.txt` | per-file +/− vs HEAD |
| `02-PORCELAIN.txt` | final worktree state |
| `02b-PORCELAIN-WORKTREE.txt` | worktree state after finding-5 fix (14 entries) |
| `03-BUILD.txt` | build exit 0; warning census; **0** in P1 files |
| `04-TEST-P1-CONTROLS.txt` | controls, threaded + single-threaded + repeats |
| `05-TEST-P1-PROVENANCE.txt` | production-path provenance assertions |
| `06-TEST-FULL-REGRESSION.txt` | pre-fix full suite (118 suites, 0 failed) |
| `07-NC7-DECISIVE-GATE.txt` | **NC-7 rejected** — decisive gate |
| `08-PROBE-MEASUREMENTS.txt` | mutation probe + authority-separability measurements |
| `09-VACUOUS-FIXTURE-REJECTED.txt` | 0-byte and missing-path refusals, exit 1 |
| `10-RESIDUAL-GAP-BOM-ONLY.txt` | **open gap**, measured, not closed |
| `11-POSITIVE-PRODUCTION-RUN.txt` | positive control via CLI |
| `11b-FINGERPRINT-JSON-RAW.json` | the emitted fingerprint, verbatim |
| `12-FINGERPRINT-JSON-VALIDATION.txt` | 4 distinct anchors; sentinel scan; `"arena"` correction |
| `13-STAGE-TOKEN-EMISSION.txt` | token emission; banners removed; absences declared |
| `14-NEW-FILES.txt` | new-file line counts |

Finding 5 and post-fix verification:

| File | Contents |
|---|---|
| `15-BINARY-IDENTITY-ALLOCATION.txt` | **finding 5** — root cause `2 × 132,852,258`, fix, control, 8/8 repeats |
| `15-binary-identity-fix-build.log` | raw decisive-command log after the fix |
| `16-TEST-FULL-REGRESSION-AFTER-FIX-J2.log` | raw full regression log (120 suites, 0 failed) |
| `17-BUILD-AFTER-CLEAN.txt` | post-`cargo clean` build log (shows the `-j 12` rlib errors) |
| `18-VERIFICATION-SUMMARY-AFTER-FIX.txt` | consolidated post-fix verification + `-j 2` disclosure |

Closure Review evidence:

| File | Contents |
|---|---|
| `20-CLOSURE-EMISSION-GATE-MATRIX.txt` | **CR-1/CR-2 decisive** — 2 paths × 4 inputs emission matrix, verbatim emitted manifest, root-cause differential, fair attribution vs HEAD |
| `21-CLOSURE-SCOPE-AND-BOUNDARY-AUDIT.txt` | **CR-3/CR-4** — porcelain, diffstat, diff --check, per-file authorization, all 72 deletions accounted for, goldens byte-clean |
| `23-CLOSURE-VERDICTS.md` | **CR-1…CR-12** verdict table with reasoning and the A1–A10 matrix |

---

## 14. Closure Review

**No source was modified during Closure Review.** Every item below is an
observation. Full reasoning: `23-CLOSURE-VERDICTS.md`.

### 14.1 Verdict table

| Gate | Subject | Verdict |
|---|---|---|
| CR-1 | V1 `binary_identity().unwrap_or_default()` | **FAIL** — rule correct, enforcement incomplete |
| CR-2 | BOM-only gap | **FAIL** — not permissible while the family is open |
| CR-3 | Final scope / diff audit | PASS |
| CR-4 | Historical boundary integrity | PASS (qualified) |
| CR-5 | Control evidence audit NC-1…NC-8 | PASS |
| CR-6 | Stage / optimizer audit | PASS (caveat disclosed) |
| CR-7 | Manifest integrity audit | **FAIL** — enforcement clause |
| CR-8 | Regression evidence | PASS |
| CR-9 | Resource-safety regression | PASS |
| CR-10 | Acceptance matrix | **FAIL** — A4, A5 |
| CR-11 | Final deliverable | PASS |
| CR-12 | Closure decision | **`P1 = OPEN`** |

### 14.2 The decisive observation

Two paths emit evidence. Only one is gated.

| PATH | INPUT | EXIT | EMITTED | fixture_identity |
|---|---|---|---|---|
| `--build-fingerprint` | missing-path | 1 | no | — |
| `--build-fingerprint` | 0-byte | 1 | no | — |
| `--build-fingerprint` | bom-only | 0 | yes | `ecaa88f7fa0bf610a5a26cf545dcd3aa` |
| `--build-fingerprint` | valid | 0 | yes | `5ed4a2c58dcdbafdcf8f26be2db3ba8d` |
| `--reproducible-check` | missing-path | 0 | **yes** | **`d41d8cd98f00b204e9800998ecf8427e`** |
| `--reproducible-check` | 0-byte | 0 | **yes** | **`d41d8cd98f00b204e9800998ecf8427e`** |
| `--reproducible-check` | bom-only | 0 | **yes** | **`d41d8cd98f00b204e9800998ecf8427e`** |
| `--reproducible-check` | valid | 0 | **yes** | **`d41d8cd98f00b204e9800998ecf8427e`** |

`d41d8cd98f00b204e9800998ecf8427e` is the MD5 of the empty string — the value
**V3 names and forbids**, and which a passing control proves `validate()`
rejects. It reached a persisted `compiler_build.json` with **exit 0**.

Root cause isolated by differential, not inference: `main.rs:249` selects the
source path with `skip(1).find(|a| !a.starts_with("--"))`, which picks the
`--iterations` **value** `"2"` instead of the file; `read_to_string("2")` fails
and `unwrap_or_default()` yields `""`.

| argv | fixture_identity |
|---|---|
| `--reproducible-check --iterations 2 <valid.sha>` | `d41d8cd9…` (empty) |
| `--reproducible-check <valid.sha>` | `5ed4a2c5…` (true content) |
| `--reproducible-check` (no file) | `4af73cbb…` (built-in default) |

**Fair attribution.** The arg-shadowing bug is **pre-existing at HEAD**
(`HEAD:wtd/src/main.rs:213` is the identical line). HEAD had *no* validation gate
at all and tracked neither `evidence_provenance.rs` nor `evidence_witness.rs`.
P1 introduced V1–V7 and the "do not publish what validation rejects" idiom,
then applied it to **one** of the two emission paths. The pre-existing bug made
the gap reachable with one ordinary command line; it is not an excuse for it.

### 14.3 CR-11 required contents — where each of the 18 items lives

| # | Required item | Location |
|---|---|---|
| 1 | baseline | §2 (IMP-0) |
| 2 | clean-worktree proof | §2, §10; `00-EXECUTION-ENVIRONMENT.txt`, `02b-PORCELAIN-WORKTREE.txt` |
| 3 | modified-file scope | §10; §14.4; `21-CLOSURE-SCOPE-AND-BOUNDARY-AUDIT.txt` |
| 4 | provenance model | §3 (two-layer design) |
| 5 | authority derivation | §4, §5 D-1 |
| 6 | stage identity | §5 D-2; `06-STAGE-SEPARATION.txt` |
| 7 | optimizer state | §5 D-3; `07-OPTIMIZER-SEPARATION.txt` |
| 8 | arena identity | §5 D-4, §6; `05-NC8-OBS1.txt` |
| 9 | witness re-derivation | §3, §4; `evidence_witness.rs` |
| 10 | positive control | §11; `03-POSITIVE-PRODUCTION-CONTROL.txt` |
| 11 | N1–N6 | §9; `04-N1-N6.txt` |
| 12 | NC-7 | §4; `02-NC7-AUTHORITY-FORGERY.txt`, `07-NC7-DECISIVE-GATE.txt` |
| 13 | NC-8 / OBS-1 | §6; `05-NC8-OBS1.txt` |
| 14 | regression | §11; `16-TEST-FULL-REGRESSION-AFTER-FIX-J2.log` |
| 15 | OOM correction | §8 finding 5; `15-BINARY-IDENTITY-ALLOCATION.txt` |
| 16 | limitations and exclusions | §7, §12; this §14.5 |
| 17 | A–O acceptance matrix | §14.4 below |
| 18 | final closure state | §14.6 below |

### 14.4 Acceptance matrix

**Scope note, flagged rather than fabricated.** CR-10 requests a matrix over
`A … O` (15 letters). The contract defines exactly **ten** criteria, `A1`…`A10`
(`HEAD-EVIDENCE-INTEGRITY-P1-CONTRACT.md` §9). No 15-letter `A…O` set exists in
any P1 document, so the five extra slots are reported as **not defined** rather
than invented.

| # | Criterion | Evidence reference | Result |
|---|---|---|---|
| A1 | `pipeline` derived from the lowering call, not a literal | `12-FINGERPRINT-JSON-VALIDATION.txt`; hardcoded `"arena"` removed | PASS |
| A2 | Authority provable without reading a label | `02-NC7-AUTHORITY-FORGERY.txt`; ledger 202–207 | PASS |
| A3 | One manifest schema; two divergent structs converge | `11b-FINGERPRINT-JSON-RAW.json`, single `schema_version` | PASS |
| A4 | No guessed/defaulted/`"unknown"` field can reach an emitted manifest | **counter-observation**: `d41d8cd9…` emitted, exit 0 | **FAIL** |
| A5 | `d41d8cd9…` is structurally impossible | V3 + NC-3 pass at rule level; value still emitted | **FAIL** |
| A6 | MIR / MIR-opt / LLVM-IR separable with stdout suppressed | `06-STAGE-SEPARATION.txt`; NC-4; 4 distinct anchors | PASS |
| A7 | The `--- كود MIR IR ---` false label and duplicate emission removed | deletion recorded in `21-…` §5(b) | PASS |
| A8 | PassManager state measured, `entry_point` recorded | anchors 0/1: `NotInvoked`/0 vs `RunPass`/6/`licm`; NC-5 | PASS |
| A9 | OBS-1 machine-detectable, no fix attempted | `05-NC8-OBS1.txt`; ledger 438–446 `diverged=true` | PASS |
| A10 | Implementation bound to a clean worktree at `7d0ac19` | §2, §10; `02b-PORCELAIN-WORKTREE.txt` | PASS |
| — | five further letters requested by CR-10 | not defined in the contract | n/a |

**No item is marked satisfied from design text.** A4 and A5 are marked FAIL
because of an observation that contradicts them.

### 14.5 Carried limitations and exclusions

1. **Emission-gate incompleteness — the reason P1 is OPEN.** `--reproducible-check`
   has no `validate()` gate (§14.2).
2. **Latent:** V1 validates only the manifest-level `compiler_binary_identity`,
   never per-anchor `binary_identity`. Unreachable today because both come from
   one `OnceLock`-memoized call, but V1 would not catch a divergence.
3. **BOM-only gap** (§7) — a representation limitation in isolation; cannot be
   accepted while the same path publishes V3-rejected documents.
4. **OBS-1 reported, not repaired**, on `determinism.rs` and both
   `certification.rs` pipelines. Out of scope by design.
5. **No pre-PassManager LLVM artifact on the production path** — declared absent
   explicitly rather than fabricated; producing one would require cloning MIR
   before the passes, a semantic change.
6. **Pre/post LLVM digests coincide on degenerate fixtures** where the six passes
   are a no-op; there the optimizer-state label and the arena `codegen_id`
   distinguish them, not the digest.
7. **`-j ≤ 3` build constraint** on this machine — environmental, not a compiler
   defect (§11).
8. **M1-R2.patch is absent from both trees.** No byte-identity is claimed; P1
   touched no `.patch` file and introduced no M1 artifact.

### 14.6 Final closure state

```
HEAD-EVIDENCE-INTEGRITY-P1
    = OPEN

failed criteria, named:
    A4, A5  →  CR-1, CR-2, CR-7 (enforcement clause), CR-10
```

The two-layer design is **validated**: NC-7 shows a structurally valid manifest
with forged authority is rejected by witness re-derivation, and the positive
production control passes on digest equality rather than on a label. The rule
set is **sound**. What failed is **enforcement completeness** — a correct rule
applied at one of two call sites that can emit evidence.

**No correction was applied.** Closure Review authorized no implementation, and
none was performed; the worktree is byte-identical to the state Implementation
left it in. For authorization only, the primary correction is to gate the second
emission path (`validate()` + exit 1 after `--reproducible-check` collects
`baseline`). Fixing the `main.rs:249` arg shadowing **alone** would be
insufficient and misleading: it removes the observed trigger while leaving the
ungated path intact, converting a live violation into a latent one.

```
OPEN
  ↓
STOP
```

Historical M1 status unchanged: **PERMANENTLY UNAVAILABLE**. M1 Closure Review,
Integration Sweep, and M2/M3 were not started and remain LOCKED.