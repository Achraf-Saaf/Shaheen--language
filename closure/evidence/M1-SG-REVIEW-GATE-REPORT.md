# M1-SG — Review-Gate Report

| | |
|---|---|
| **Contract** | `M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md` Revision 3 |
| **Baseline** | HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Scope** | **X2-c**, **B5**, and contract **P1–P3** only. Nothing else. |
| **Status** | **EVIDENCE COMPLETE — AWAITING ARCHITECTURAL REVIEW.** Closure **not** authorised. **Nothing committed.** |
| **Artifacts** | `m1sg_regression.txt` (AC-11), `m1sg_b5_run.txt`, `m1sg_x2c_run.txt` (all under `C:\Users\user\AppData\Local\Temp\opencode\`) |

This report separates the three checks the contract requires be kept separate
(Rule X4.3) and reports each finding on its own evidence. It does **not** declare any
finding `Resolved`. It exists so the architectural review can decide whether to advance
to Closure; the stop condition is in §9.

---

## 1. Scope compliance

**Implemented**

| Item | Contract rule | Where |
|---|---|---|
| `FixtureDisposition { Accepted, Rejected, Unavailable }` (exit 0/2/3) | P1–P3 | `wtd/src/evidence_provenance.rs` |
| `Disposition { outcome, terminal_stage, detail }`, **mandatory** on `EvidenceManifest` | P1 | `wtd/src/evidence_provenance.rs` |
| Violations `MissingDisposition`, `AnchorsPublishedWithoutAcceptance`; V4/V5 scoped to `Accepted` | P1 | `wtd/src/evidence_provenance.rs::validate` |
| Production disposition + `report.exit_code()` | P2/P3 | `wtd/src/main.rs` (`--build-fingerprint`) |
| `classify_source`, anchor gating | P1 | `wtd/src/determinism.rs` |
| `ArenaPolicy`, `derive_witness`, `build_manifest` (disposition) | X2-c | `wtd/src/evidence_witness.rs` |
| B5 regression gate (4 bindings) | §6.1, B-R1 | `wtd/tests/m1_sg_b5.rs` |
| X2-c experiment (6 invariants, `InvalidExperiment` verdict) | §1.3, X4.x | `wtd/tests/m1_sg_x2c.rs` |

**Untouched, as required**

- Goldens unchanged; **no `expected.ll` created**.
- **F4 / OBS-1** stays `Not Authorized` — the arena divergence is recorded, never repaired.
- **F5 / X1** stays `Withdrawn — Final` — not reopened.
- **`RejectAmbiguousWitness`** retained; the 8 fixtures stay in the corpus.
- No fixture using `ع X = ...` was "repaired" into validity. `ع` is an ordinary
  identifier, not a declaration keyword (`متغير`/`دع`); those fixtures are genuinely
  invalid, so their rejection is correct. Where a test intended a valid declaration the
  fixture was migrated (e.g. the determinism fixtures' `ع ن`/`ع م` → `متغير ن`/`متغير م`);
  where a test intentionally exercises invalid input the assertion was changed to verify
  rejection, not acceptance.
- Net test-count preserved (the standalone B2 test was folded into an existing test).

**Repository state**: HEAD detached at `7d0ac19`. The `p1_*` / `m1_sg_*` tests and
`src/evidence_provenance.rs`, `src/evidence_witness.rs` are **untracked**; `determinism.rs`,
`main.rs`, `lib.rs`, `certification.rs`, `build_fingerprint.rs`, `golden_test.rs`,
`arena_to_mir.rs`, `ast_to_mir.rs`, `semantic_arena.rs`, `shahin.toml`,
`compiler_kpi_week1.{json,md}` are **modified**. **Nothing is committed.**

---

## 2. AC-11 — full regression gate

**Command** (`cargo clean` + full default suite):
`cargo test --offline --locked -j 2 --message-format short`
→ `m1sg_regression.txt`, wall time 25.8 min.

### 2.1 Raw runner output

```
---- AC-11 tally ----
  'Running' suite lines : 124
  aggregated passed     : 3226
  aggregated failed     : 0
  ok lines              : 3226
  FAILED lines          : 0
  ignored lines         : 37
  panic/abort markers   : 1
  'test result:' lines  : 124
  cargo exit            : 0

  baseline was: 121 suites / 3226 passed / 0 failed / exit 0
  AC-11 NON-REGRESSION : VIOLATED
```

### 2.2 The `VIOLATED` verdict is a false positive

The runner's predicate is
`code==0 && failed==0 && panics==0 && aggF==0 && suites>=121 && aggP>=3226`.
Every term passed **except** `panics==0`. `$panics` uses the regex
`panicked at|error: test failed|abort` (case-insensitive), which matched the substring
`abort` inside a **passing test's name**:

```
test inv_e1_7_shadow_mode_does_not_abort_clean_program ... ok
```

There is **no** `panicked at` and **no** `error: test failed` anywhere in the run
(corrected count = 0 each). The `$suites >= 121` term also passed.

### 2.3 Corrected tally

| Metric | Value |
|---|---|
| test targets (`test result:` rows) | 124 |
| **passed** | **3226** |
| **failed** | **0** |
| actual `panicked at` / `error: test failed` | 0 / 0 |
| ignored | 37 |
| cargo exit | **0** |

**AC-11 substance holds: 3226 passed / 0 failed / 0 panics / exit 0.**

### 2.4 The 124-vs-121 target delta

The three additional targets are the M1-SG evidence binaries, all `#[ignore]`d, all
untracked, each contributing **zero** passing tests:

| Target | Result row |
|---|---|
| `tests\m1_sg_b5.rs` | `0 passed; 0 failed; 4 ignored` |
| `tests\m1_sg_evidence.rs` | `0 passed; 0 failed; 6 ignored` |
| `tests\m1_sg_x2c.rs` | `0 passed; 0 failed; 3 ignored` |

Their addition is exactly why the target count rose 121 → 124 while `passed` stayed at
3226. The `p1_*` controls' 34 passing tests are already inside the 3226 baseline. **No
existing suite lost a test and no passing test regressed.**

> The literal contract string "121 suites" is a *floor*; the runner's own
> `$suites -ge 121` test passed. The only breach was the naming false positive above.

---

## 3. X2-c (F8) — per-invariant state → verdict

**Command**: `cargo test --offline --locked -j 2 --test m1_sg_x2c -- --ignored --nocapture --test-threads=1`
→ `m1sg_x2c_run.txt`. The corpus test **fails by design** (it asserts all six invariants
are proved); 2 passed, 1 failed.

### 3.1 Measurement

| Metric | Value |
|---|---|
| distinct fixtures | 118 |
| tracked files | 150 |
| stage configurations | 3 (Mir, MirOpt, LlvmIr-pre) |
| comparisons performed | 90 |
| bodies **identical** | 89 |
| bodies **differ** | **1** |
| stage derivations refused | 264 |

### 3.2 X4.1 invariants — each measured, none assumed

| # | Invariant | State |
|---|---|---|
| 1 | fixture bytes identical | **PROVED** |
| 2 | compiler binary identity identical | **PROVED** |
| 3 | process identity identical | **PROVED** |
| 4 | stage configuration identical | **PROVED** |
| 5 | module-name constant identical | **PROVED** |
| 6 | the only intended difference is `ArenaPolicy` | **UNPROVEN** |

Invariant 6 is tested by a **same-policy repeat** — deriving the same fixture twice under
the *same* policy, with no intended difference at all, and requiring byte-identical
bodies. It is not reproducible:

```
G-063.sha / Mir    : lowering=1700 codegen=Some(1700)  vs  lowering=1703 codegen=Some(1703)
G-063.sha / MirOpt : lowering=1721 codegen=Some(1721)  vs  lowering=1724 codegen=Some(1724)
```

### 3.3 The single cross-policy difference is NOT attributable to policy

```
G-063.sha / Mir : HeadFaithful len=2758 hash=0f9e82cf… | Canonical len=2758 hash=940d281d… | first diff at byte 1272
```

The **one** body that differs across policies lands on the **same fixture** that fails
the same-policy repeat. Process-global arena state (`lowering_id`/`codegen_id`) leaks into
the body within a process, so the difference cannot be attributed to `ArenaPolicy`. The
earlier "G-063 ArenaPolicy leak" reading stays **withdrawn** and is **not** reported as
policy leakage.

### 3.4 Verdict

**`InvalidExperiment`** — invariants 1–5 proved, invariant 6 unproven.
**Neither `Pass` nor `Fail` may be recorded.**

> Rule X4.2 — this establishes **nothing** about CLI↔library agreement and does **not**
> validate any CLI manifest. Equal hashes here would validate neither (Rule X4.3).

**F8 remains `Unmeasured` (BLOCKING).** A valid experiment did not complete. Its
remediation stays `Not Authorized` (X2-c is evidence-only).

---

## 4. B5 (F9) — entry-point proof → rejection result

**Command**: `cargo test --offline --locked -j 2 --test m1_sg_b5 -- --ignored --nocapture --test-threads=1`
→ `m1sg_b5_run.txt`. **All four bindings pass** (`4 passed; 0 failed`).

### 4.1 The input is built to be maximally favourable to a false pass

- schema-valid manifest, 4 well-formed anchors (Mir, MirOpt, LlvmIr-pre, LlvmIr-post);
- each anchor's `artifact_hash` is SHA-256 **recomputed over its own body**;
- `fixture_identity = 39bdc61376e660d76ef9e3d70345226e` — the true MD5 of the source bytes,
  computed with production's own `hash_str`, not copied;
- the source is **known to fail compilation** (`استورد رياضيات` — an import, which the
  front end cannot parse);
- `disposition` **absent** (today's schema) — represented as `None`.

Test 1 (the control's control) confirms `0` incidental violations, so B5 cannot pass for a
malformed manifest.

### 4.2 Library binding — the exact call `main.rs` makes

`EvidenceManifest::validate()` **rejects** the adversarial manifest:

```
validate() rejected it with 0 incidental, 1 disposition violation(s)
    - MissingDisposition
incidental=0  disposition-named=1
verdict = PASS
```

The rejection **names a disposition** (it is not incidental).

### 4.3 Process binding — the real binary, end to end

`target\debug\shahin.exe --build-fingerprint failing_fixture.sha`:

```
exit code : 3
stderr    : ℹ️  disposition = Unavailable (parse)
persisted manifest: evidence.stage_anchors.len() = 0
persisted manifest: evidence.disposition.outcome = Unavailable
verdict = PASS
```

The production path **rejects and records the failure with no anchors**. A separate
helper cannot make this pass, and a production path that diverged from the helper could
not either (Rule B-R1, both directions).

### 4.4 Rule-P3 binding

```
Unavailable (imports)  -> exit 3
Rejected   (undefined) -> exit 2
verdict = PASS
```

`Rejected` and `Unavailable` are non-zero and **distinguishable without parsing text**.

### 4.5 Result

**B5 = Pass.** F9 moves to **`Implemented — Unverified`**; its claim *the boundary is
unenforced* becomes **`Void`**. Finding status stays `Observed`. F9 is no longer blocking
at this gate, but it is **not `Resolved`**.

---

## 5. F2 — behavioural proof, recorded independently of B5

F2 is the **wrong behaviour**; F9 is the **guard**. F2 is not "solved" by B5 passing, so
its own behavioural control is the persisted-artifact read-back inside the process
binding (test 3), which inspects what the shipping command actually wrote:

```
persisted manifest: evidence.stage_anchors.len() = 0
persisted manifest: evidence.disposition.outcome = Unavailable
```

Before P1–P3 a source that failed compilation received a schema-valid **4-anchor**
success manifest and exit 0. Now it receives a manifest that **carries the failure** and a
non-zero exit. That is F2's behaviour demonstrated on the production output itself.

**F2 → `Implemented — Unverified`** (claim stays `Void`). Not `Resolved`; not inferred
from B5.

---

## 6. Finding status after this gate

| # | Finding | Claim | Remediation | Note |
|---|---|---|---|---|
| F1 | Missing `expected.ll` | `Unestablished` | `Implemented — Unverified` | unchanged |
| **F2** | Manifest for uncompiled sources | `Void` | `Implemented — Unverified` | behavioural proof recorded (§5) |
| F3 | Empty MIR `[]` artifact | `Unestablished` | `Authorized — Pending Implementation` | unchanged; G-031/G-035 still open |
| F4 | OBS-1 arena divergence | `Void` | `Not Authorized` | unchanged, recorded not repaired |
| F5 | Module-name divergence | `Withdrawn — Final` | `Not Authorized` | unchanged |
| F6 | `RejectAmbiguousWitness` | `Unestablished` | `Authorized — Pending Implementation` | unchanged |
| F7 | Masked assertion | `Unestablished` | `Authorized — Pending Implementation` | unchanged |
| **F8** | ArenaPolicy leakage — **BLOCKING** | `Unmeasured` | `Not Authorized` | X2-c = `Invalid Experiment` |
| **F9** | B5 / P1 boundary | `Void` | `Implemented — Unverified` | B5 ran against production |

F1 / F3 / F6 / F7 moved **only** as already recorded before this gate; this gate changed
nothing about them. No finding is `Resolved`.

---

## 7. Disclosures and residual observations

1. **`--reproducible-check` P3 gap — disclosed, not fixed.** For a non-`Accepted` source
   it validates then `return`s (exit 0) (`wtd/src/main.rs:333-453`), whereas
   `--build-fingerprint` exits non-zero. The contract names **`--build-fingerprint`** as
   the production verification entry point (§6.1, Rule X4.3), and that is what B5 binds
   to. Repairing `--reproducible-check` would flip the passing test
   `bom_only_gap_is_unchanged_and_is_not_an_invalid_persistence`, so it is left as a
   **residual observation** for the review, not repaired under this scope.

2. **AC-9 corrected.** Determinism holds **across separate CLI spawns**, but **not within
   a process** — the same process repeated derivation drifts (`lowering=1700`→`1703`).
   That is invariant 6's measurement, and it is the reason X2-c is `Invalid Experiment`.

3. **The 88 `Unavailable` fixtures are not regressions** — they are the front end's
   unimplemented surface (imports, impl blocks, binary trait methods, tuple patterns,
   top-level statements). The boundary is sharp: `G-029` parses, `G-030` does not.

4. **Two root causes remain `Not determined`**: why G-031/G-035 drop, and why constants
   classify unambiguously while enums/traits do not. Q8 stays open.

5. **Suite count.** The AC-11 target count is 124, not the recorded 121, because this
   work adds three all-`#[ignore]`d evidence binaries (§2.4). No passing test was lost.

---

## 8. What this report does NOT claim

- Not that M1-SG is ready for Closure.
- Not that any finding is `Resolved`.
- Not that `ArenaPolicy` does or does not leak — that question is **unanswered**.
- Not that the CLI manifest and the library witness agree — that claim is `Withdrawn — Final`.
- Not that all 118 fixtures compiled.

---

## 9. Stop condition

Evidence is complete for **X2-c**, **B5**, and **P1–P3**. This report stops at the evidence
gate and **does not** request Closure. The architectural review decides whether the
P1–P3/B5 remediation stands and whether the next step (Closure Review) is authorised.

**No commit has been made. The working tree is left exactly as measured.**
