# HEAD-EVIDENCE-INTEGRITY-P1 — A4/A5 Remediation Report

**Status after this work:** `IMPLEMENTATION COMPLETE → LIVE EVIDENCE ATTACHED`
**P1 state:** **`OPEN`** (unchanged — closure is not self-declared; see §8)
**Remediated criteria:** `A4`, `A5`
**Baseline:** the existing P1 implementation state in the clean detached P1 worktree
**Historical M1:** `PERMANENTLY UNAVAILABLE` (untouched)

---

## 1. What was authorized, and what was actually the defect

The order directed a **gate-path repair**, explicitly warning that an
argument-parsing repair alone would be false closure. That warning was correct,
and the reason is worth stating precisely because it shaped the whole change.

Closure Review falsified `A4` and `A5` by observation:

```
--reproducible-check
        ↓
build manifest
        ↓
❌ validate() missing          ← DEFECT-A
        ↓
persist compiler_build.json
        ↓
exit 0
```

against the sibling path

```
--build-fingerprint
        ↓
validate()                     ← already present
        ↓
invalid provenance
        ↓
exit 1
```

The decisive observation from Closure Review was that the *same rule* rejected on
one path and published on the other. Two defects combined to produce it:

| | Defect | Nature |
|---|---|---|
| **DEFECT-A** | `--reproducible-check` reached persistence with no `validate()` call anywhere on its path | the real A4/A5 failure |
| **DEFECT-B** | `raw_args.iter().skip(1).find(\|a\| !a.starts_with("--"))` cannot distinguish a flag from a flag's **value**, so `--iterations 2` yielded `"2"` as the fixture path; the failed read became empty content via `unwrap_or_default()` | the trigger that made A reachable on an ordinary command line |

DEFECT-B is a **reachability** defect. DEFECT-A is the **invariant** defect.
Repairing only DEFECT-B would remove the observed trigger while leaving the
manifest boundary unguarded — converting a live violation into a latent one.
Both were repaired.

---

## 2. Root cause preserved (order §2)

DEFECT-A and DEFECT-B are recorded here verbatim in intent, and both are visible
in the diff of `wtd/src/main.rs`:

* **DEFECT-A** — the manifest was built by `collect_fingerprint` and written by
  `std::fs::write("compiler_build.json", &json)` with no intervening
  `validate()`. V1–V7 were correct and decisive **in isolation**; the command did
  not consult them. A validator that nothing calls is not a boundary.
* **DEFECT-B** — with `--reproducible-check --iterations 2 <fixture>`, the scan
  returned `"2"`. `std::fs::read_to_string("2")` failed, and
  `unwrap_or_default()` turned that failure into the **empty string**, whose
  legacy MD5 is `d41d8cd98f00b204e9800998ecf8427e` — precisely the value rule V3
  exists to forbid, and precisely the value observed persisted to disk with exit 0.

Attribution note: the arg-shadowing scan is **pre-existing at HEAD**
(`HEAD:wtd/src/main.rs:213` is the identical expression). It was not introduced
by P1. The **missing gate** is the P1 gap: P1 added the manifest to this path but
did not add the gate that the other manifest path already had. A pre-existing bug
made the gap reachable; it is not an excuse for it.

---

## 3. Architecture now in force (order §3)

```
argument parsing
        ↓
correct fixture selection        positional_fixture()  (main.rs:97)
        ↓
evidence generation
        ↓
EvidenceManifest
        ↓
validate()                       main.rs:396 (--reproducible-check)
        ↓
 ┌───────────────┐
 │               │
 valid         invalid
 │               │
 ↓               ↓
persist        reject        exit != 0, nothing written
 │               │
exit 0         exit != 0
```

### 3.1 Every persistence point, and whether it is gated

Enumerated mechanically (`grep 'fs::write' wtd/src/main.rs`) rather than assumed:

| Line | Artifact | Carries `EvidenceManifest`? | `validate()` gate |
|---|---|---|---|
| 297 | `compiler_build.json` (`--build-fingerprint`) | **yes** — `BuildFingerprint.evidence` | **yes**, line 274 |
| 416 | `compiler_build.json` (`--reproducible-check`) | **yes** — `BuildFingerprint.evidence` | **yes**, line 396 ← *added* |
| 240 | `determinism.json` (`--determinism`) | **no** — see below | n/a |
| 436/453/470/487 | stdout-only reports (quality, panic, dead-code, unsafe audit) | **no** — no `evidence_provenance` reference | n/a |

The `--determinism` path was checked rather than assumed: `CertificationReport`
(`certification_center/mod.rs`) stores only `timestamp`, `pipeline`, `version`,
`status`, `sections`. Its `DeterminismReport` parameter is consumed inside
`new()` and reduced into strings, so **no manifest field reaches
`determinism.json`**. It therefore required no gate for A4/A5. It *did* carry the
identical DEFECT-B scan, which was repaired (see §5).

**No manifest-carrying emission path bypasses validation.** This is asserted
mechanically by control `a4_no_emission_path_persists_without_the_gate`, which
also asserts that `determinism.json` contains neither `"stage_anchors"` nor
`"fixture_identity"` — so if a future change ever starts embedding a manifest
there, the control fails and demands a gate.

---

## 4. The validation boundary (order §4)

The gate runs **immediately before persistence** and **aborts** the command.
It does not print-and-continue, does not downgrade to a warning, and does not use
`unwrap_or_default()` to manufacture a valid-looking value:

```rust
if let Err(violations) = baseline.evidence.validate() {
    eprintln!("❌ دليل النِسَب غير صالح — لم يُصدر:");
    for v in &violations {
        eprintln!("   - {:?}", v);
    }
    std::process::exit(1);
}
```

`OBS-1` is surfaced on this path too, exactly as `--build-fingerprint` already
did — reported, never repaired, never used to suppress persistence.

One further hardening on the same path: the persistence `if ... .is_ok()` had no
`else`, so a failed write printed nothing and still exited 0. It now exits 1 on a
failed write, so "invalid provenance cannot exit successfully" (INV-P1-B) holds
for the write step as well as the validation step.

---

## 5. Argument parsing (order §5)

Added one module-level helper (`main.rs:97`), used at all three call sites
(`194` `--determinism`, `249` `--build-fingerprint`, `317` `--reproducible-check`):

```rust
fn positional_fixture(raw_args: &[String]) -> Option<&str> {
    const VALUE_FLAGS: &[&str] = &[
        "--verify", "--dump-before", "--dump-after", "--stop-after",
        "--iterations", "--quality",
    ];
    let mut i = 1; // argv[0] is the program name
    while i < raw_args.len() {
        let a = raw_args[i].as_str();
        if VALUE_FLAGS.contains(&a) { i += 2; continue; }  // flag AND its value
        if a.starts_with("--")     { i += 1; continue; }  // bare flag
        return Some(a);                                   // positional fixture
    }
    None
}
```

Flag / flag-value / positional are now distinguished mechanically rather than by
a `starts_with("--")` heuristic.

**Disclosed divergences and scope notes — stated rather than buried:**

* The list is the value-taking set already applied by the `skip_next` filter at
  `main.rs:~473` **plus `--quality`**. `--quality` is included because
  `real_main` reads a value after it even though the older filter omits it;
  leaving it out would let a *directory* name be read as a fixture, which is the
  same class of bug. This is a deliberate divergence from the older filter.
* All three previously-identical scans were converted, not just the one the
  differential exercised. Leaving two copies of the same latent defect while
  claiming the parser distinguishes flag/value/positional would have been
  inconsistent. This is not a CLI redesign: no flag was added, removed, or
  redefined.
* **Residual ambiguity, not solved:** a negative numeric literal as a
  positional fixture (e.g. `--reproducible-check -1`) is not handled by the
  `starts_with("--")` test. Out of scope for this order and disclosed rather than
  silently claimed as fixed.

### Provenance invariants

| | Invariant | How it is now enforced |
|---|---|---|
| **INV-P1-A** | every persisted manifest passed `validate()` | gate at 396 before write at 416; gate at 274 before write at 297 |
| **INV-P1-B** | invalid provenance cannot exit successfully | `std::process::exit(1)` on `Err`, plus non-zero exit on a failed write |
| **INV-P1-C** | failed source resolution cannot manufacture accepted identity | `unwrap_or_default()` removed; a read failure and a blank fixture both `exit(1)` |
| **INV-P1-D** | argument values cannot masquerade as fixture paths | `positional_fixture()` skips flag values at all 3 call sites |
| **INV-P1-E** | authority is still mechanically derived | untouched; all 4 anchors still report `authority` |
| **INV-P1-F** | witness verification remains content-hash based | untouched; NC-7 still decisive |

---

## 6. Live evidence

All records are in `closure/evidence/HEAD-EVIDENCE-INTEGRITY-P1-EVIDENCE/`.

| Record | Order clause | Result |
|---|---|---|
| `REPRODUCIBLE-CHECK-MISSING-PATH.txt` | §6 | **exit 1, nothing persisted** |
| `REPRODUCIBLE-CHECK-ITERATIONS-REGRESSION.txt` | §7 | **exit 0, `fixture_identity = 5ed4a2c5…` = the fixture's real MD5** |
| `INVALID-MANIFEST-PERSISTENCE-REGRESSION.txt` | §8 | **exit 1, nothing persisted** |
| `POSITIVE-PATH-REAL-FIXTURE.txt` | §11 | **exit 0, persisted, clean compile, 4 distinct anchors** |
| `NC7-POST-REMEDIATION.txt` | §9 | **`REJECTED — claimed=ArenaToMir observed=AstToMir`** |
| `CONTROL-SUITE-POST-REMEDIATION.txt` | §10 | **6 new + 28 pre-existing controls, 0 failed** |

### 6.1 The trigger is gone (order §7)

`--reproducible-check --iterations 2 <fixture>` now yields
`fixture_identity = 5ed4a2c58dcdbafdcf8f26be2db3ba8d`, which is the **genuine
MD5 of the fixture file**, independently confirmed against Python's `hashlib`:

```
md5(valid fixture)   = 5ed4a2c58dcdbafdcf8f26be2db3ba8d   ← observed
md5("2")              = c81e728d9d4c2f636f067f89cc14862c   ≠ observed
md5("")  = EMPTY_MD5  = d41d8cd98f00b204e9800998ecf8427e   ≠ observed
```

### 6.2 The forbidden value can no longer be persisted (order §8)

This is the direct A4/A5 regression, and it asserts the **side effect**, not a
validator return value:

```
empty fixture, no --iterations   → exit 1, no compiler_build.json
empty fixture, with --iterations → exit 1, no compiler_build.json
```

`d41d8cd9…` is structurally unreachable as *persisted* provenance: an empty
fixture is rejected at the source-read step, and the gate independently rejects
any manifest that reached that far with a vacuous field.

### 6.3 Oracle design — stated so the controls cannot be accused of self-confirming

`fixture_digest()` is **SHA-256** (it backs each anchor's `fixture_hash`), while
the manifest-level `fixture_identity` is a **legacy MD5** preserved bit-for-bit
for golden compatibility. These are deliberately different functions. Rather than
duplicate an MD5 implementation into the test file and compare against a
recomputation of the same code path, the oracles are **cross-path differentials**:

```
--reproducible-check --iterations 2 <fixture>   ─┐
--reproducible-check              <fixture>    ─┼─→ all three must AGREE
--build-fingerprint               <fixture>    ─┘   and none may equal EMPTY_MD5
```

This is strictly stronger than recomputing one digest: it would also catch a
wrong digest, a **substituted** digest, and a **stage-substituted** digest.
Control `R3` additionally pins `fixture_digest("") == SHA256_OF_EMPTY` so no later
control can silently conflate the two functions.

### 6.4 Two findings worth recording

**(a) The positive control was initially built on a program that does not
compile.** The differential fixture `fn main() { let x = 1; }` is **not valid
Shahin** — `let` is not a keyword — so semantic analysis rejects it, and the
manifest is *still* persisted with exit 0. That is correct for A4/A5 (the gate
governs provenance, not compilation success), but it is the wrong basis for a
claim about manifest *quality*. The positive control was therefore re-based on
`tests/reproducers/nested_struct_literal.sha`, a real Shahin program, which
compiles clean and yields **four pairwise-distinct** anchors
(`74285d1b…`, `7ac07779…`, `d0b4ac89…`, `72c596fd…`, with
`evidence.fixture_identity = 3cecac45fe37bf7ab250838b3f5c01c0`). Both records are
attached; neither is presented as a substitute for the other.

**(b) The emitted document is a hybrid.** `compiler_build.json` carries legacy
top-level fingerprint fields (`input_hash`, `ast_hash`, `binary_hash`, …)
alongside a nested `evidence` object holding the P1 manifest
(`schema_version: "p1-evidence-1"`, 4 anchors, `compiler_binary_identity` 64 hex
= SHA-256, `fixture_identity` 32 hex = MD5). Recorded because an early probe in
Closure Review misread the schema and misreported field names. The controls assert
against the `evidence` object specifically.

### 6.5 BOM-only limitation — still OPEN, deliberately not closed (order §2 note)

```
BOM-only fixture (EF BB BF) → exit 0, persisted
evidence.fixture_identity = ecaa88f7fa0bf610a5a26cf545dcd3aa
```

That value is the **genuine MD5 of three real bytes** — independently confirmed
— which is precisely why no V-rule fires. The gap is therefore a
**representation** limitation, and it is **not** an A4/A5 vector: the manifest
that reaches disk is one `validate()` accepts.

It remains an **open limitation** and is *not* filed as accepted. Control
`bom_only_gap_is_unchanged_and_is_not_an_invalid_persistence` exists so that
"the gap still exists" cannot be quietly redefined as "the gap is fixed" — it
asserts the gap is still open *and* that it is not an invalid persistence.

---

## 7. Regression (order §15)

```
cargo clean                                          → exit 0
cargo test --offline --locked -j 2 --message-format short
```

| Metric | Value |
|---|---|
| exit code | **0** |
| test suites (`test result:` lines) | **121** (120 pre-existing + 1 new) |
| total passed | **3226** |
| total failed | **0** |
| panics | **0** |
| aborts | **0** |
| elapsed | 1,509 s (25.1 min) |

Strict failure signatures (`^test result: FAILED`, `could not compile`, `error[E`,
`panicked at`, `STATUS_STACK`, `0xc0000409`, `memory allocation of`): **NONE**.

`-j 2` is the previously disclosed resource-safe parallelism for this machine;
the default `-j 12` fails on truncated dependency artifacts. That is
**environmental**, not a compiler defect, and is recorded as such rather than as a
source failure.

One honest note on the OOM seen *during* this work: an early draft of the anchor
extraction loop in the new control mixed `rest`-relative offsets into an absolute
cursor, so it failed to advance and pushed until an 8 GiB allocation failed
(`0xC0000409`). This was a **defect in the control**, diagnosed from a backtrace
(frame 9 = `p1_a4_a5_remediation.rs`), fixed by using absolute offsets plus a
hard bound, and is disclosed rather than quietly deleted. The final run is clean.

---

## 8. State and boundary

### 8.1 Scope audit

Porcelain after the work: **15 entries — 8 modified, 7 untracked**, i.e. the
Closure Review baseline (8 modified) plus exactly one new file.

`git diff --check` → **exit 0**.

Three tracked files briefly became dirty **as a side effect of running the test
suite**, and were restored:

| File | Nature of the change | Action |
|---|---|---|
| `wtd/compiler_kpi_week1.json` | `timestamp` field only (`1788605958` → `1790860392`) | restored |
| `wtd/compiler_kpi_week1.md` | `timestamp` field only | restored |
| `wtd/shahin.toml` | **no content diff** (line-ending/mtime only) | restored |

These are generated artifacts, not implementation. They are disclosed because
silently reverting them would misstate the worktree.

**Implementation delta of this remediation is confined to:**

* `wtd/src/main.rs` — modified (the 3 parser call sites, the helper, the gate)
* `wtd/tests/p1_a4_a5_remediation.rs` — new (6 controls)

No file was committed; HEAD remains detached at `7d0ac19`.

### 8.2 Scope prohibitions honoured

OBS-1 **not** repaired (only surfaced, matching `--build-fingerprint`); Arena
identity **not** globally repaired; TypeId semantics, `ArenaToMir`, M1 goldens
and `M1-R2.patch` untouched; `llvm_evidence.rs` **not** recreated; historical M1
provenance **not** restored; no compiler semantics outside evidence integrity
changed; Integration Sweep and M1 Closure Review **not** begun.

### 8.3 P1 remains OPEN

Per order §16, closure is **not** self-declared. This report asserts only that
the implementation and its live evidence exist. `A4 = PASS` and `A5 = PASS` must
be determined by a **new Closure Review** against this evidence.

**Boundary:**

```
Implementation → Live Evidence → Closure Review → STOP
```

`M1 = PERMANENTLY UNAVAILABLE`. M1 Closure Review, Integration Sweep and M2/M3
remain **LOCKED**.

### 8.4 Open limitations carried forward

1. **BOM-only gap** — OPEN, measured not assumed (§6.5). Not an A4/A5 vector.
2. **V1 scope is manifest-level only.** `validate()` checks
   `compiler_binary_identity` at the top level but does **not** check each
   anchor's `binary_identity`. Latent hardening, may be deferred with
   disclosure; unchanged by this remediation.
3. **`--quality` divergence** from the older `skip_next` filter (§5), disclosed.
4. **Negative-numeric positional fixtures** unhandled (§5), disclosed.