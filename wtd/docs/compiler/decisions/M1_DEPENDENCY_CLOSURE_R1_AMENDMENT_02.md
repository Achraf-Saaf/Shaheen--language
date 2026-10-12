# M1 Dependency Closure R1 — Amendment 02

**Status:** Ratified record. Amends `M1_DEPENDENCY_CLOSURE_R1.md` and
`M1_DEPENDENCY_CLOSURE_R1_AMENDMENT_01`.

**Scope:** Terminology and artefact accounting for the M1 candidate only.
No code change. No change to the ratified artefact. No change to the DOD6
prerequisite, which remains separately tracked.

---

## 1. Why this amendment exists

Amendment 01 recorded that the M1 candidate is **7 files**, not the 4 files
of the original ABI attribution. It also observed that the R1/R2 hunk count
"does not describe them".

Amendment 01 left the hunk number untouched, because the number was inherited
from the ratified artefact and the artefact had not been re-counted. This
amendment re-counts the artefact directly and therefore corrects the number.
R1 and Amendment 01 remain hash-pinned and are not edited.

---

## 2. The two distinct quantities

These are different measurements of different things. They are not
interchangeable and neither is a correction of the other.

### 2.1 M1 candidate build footprint — 7 files

The number of source and test files that must change for the crate to compile
with M1 present.

| File | Role | Hunk(s) | +add | −del |
|---|---|---|---|---|
| `wtd/src/mir.rs` | ABI surface — `MirFunction.return_type` authority | 2 | 13 | 0 |
| `wtd/src/ast_to_mir.rs` | ABI surface — canonical return type | 6 | 96 | 9 |
| `wtd/src/arena_to_mir.rs` | ABI surface — void/return authority | 5 | 74 | 0 |
| `wtd/src/mir_to_ir.rs` | ABI surface — void LLVM ABI | 8 | 125 | 30 |
| `wtd/src/alias_analysis.rs` | M1 completion — `return_type: None` ×2 | 2 | 2 | 0 |
| `wtd/src/mir_canonicalize.rs` | M1 completion — `return_type: None` ×1 | 1 | 1 | 0 |
| `wtd/src/mir_cfg.rs` | M1 completion — `return_type: None` ×1 | 1 | 1 | 0 |
| **Total** | | **25** | **312** | **39** |

### 2.2 M1 hunk count — 25, not 24

The ratified artefact contains **25** hunk headers across 7 files:

| Group | Files | Hunks |
|---|---|---|
| M1 ABI surface | `mir.rs`, `ast_to_mir.rs`, `arena_to_mir.rs`, `mir_to_ir.rs` | **21** |
| M1 test-literal completion | `alias_analysis.rs`, `mir_canonicalize.rs`, `mir_cfg.rs` | **4** |
| **Total in artefact** | 7 | **25** |

The figure carried in R1/R2 was **24**. It is not reproducible from the
ratified artefact and is hereby corrected to **25**.

Likely cause: hunk boundaries are a property of the diff that produced them,
not of the change itself. Two of the `mir_to_ir.rs` hunks —
`@@ -2915,18 +2952,6 @@` and `@@ -2948,7 +2973,22 @@` — cover adjacent
regions of the same function. A hunk count taken from a differently-bounded
diff of the same semantic change can differ by one without any semantic
difference. This amendment does not assert that as fact; it records that the
discrepancy is a boundary artefact, not a footprint difference, because:

- the file footprint is 7 in both readings;
- the delta against HEAD is 7 changed files, 0 unexpected, 0 missing, 0 added
  in both readings;
- the 4 completion hunks are provably `return_type: None,` and nothing else.

### 2.3 The distinction, stated for the record

```
24 hunks
    -> SUPERSEDED. The ratified artefact has 25.

25 hunks
    = M1 reconstruction units in the ratified artefact
      (21 ABI surface + 4 test-literal completion)

7 files
    = total source/test footprint required
      for the M1 candidate to build cleanly

hunk count != file footprint
```

---

## 3. Why the extra 3 files are M1 and not external

M1 adds `return_type: Option<CompilerTypeId>` to `Mir::MirFunction`. Three
further files construct `MirFunction` literals inside `#[cfg(test)]` modules
and therefore stop compiling when the field exists but is not initialised.

The working tree inserts three lines at each such site. Only one is M1. Proof
of exclusion, re-verified against the ratified artefact rather than asserted:

- `HEAD`'s `MirFunction` declares **16** fields and contains neither
  `move_records` nor `drop_records`, so those two initialisers are external
  OGA-DROP-I work. Field sets were compared by brace-matched extraction, not
  by line count;
- M1 takes `MirFunction` from 16 fields to 17. Exactly one field is added,
  `return_type`. Zero fields are removed or renamed;
- in the artefact, `move_records` and `drop_records` occur **once each**, both
  inside the patch header, in the exclusion list at lines 15–16. Neither
  appears in any hunk body;
- the 4 added lines in these 3 files are, verbatim and in full:
  `return_type: None,` — 4 insertions, 0 deletions, 0 external fields.

---

## 4. Ratified artefact

| Property | Value |
|---|---|
| File | `M1-R2.patch` |
| Size | 26848 bytes |
| SHA256 | `21D35A28EFFBC5C600EE756A748EB5DD234E1DA68088C7DCC048CF2A326D7E7C` |
| Base | `HEAD` = `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` |
| `git apply --check` | 0 |
| `git apply` | 0 |

`MirFunction` field accounting, verified by brace-matched extraction on the
extracted trees rather than on the working tree:

| Tree | Fields | Added | Removed |
|---|---|---|---|
| HEAD | 16 | — | — |
| M1 candidate | 17 | `return_type` | none |

The artefact's own `index` lines were used as an independent cross-check of
the measured delta. Example: `index 0e374ef..f5249c2` for
`wtd/src/alias_analysis.rs`, matching the independently computed blob pair.

`DOD6-PREREQ-R1.patch` (1392 bytes,
`A988C82F8AD79FEE92D19E2BA7083885CF677DB4383983F1D9F70D803EBE05B4`) remains
separate and is not counted in any M1 quantity above.

---

## 5. Excluded by construction

Absent from the candidate, verified present-or-absent rather than assumed:

| Item | In artefact | In candidate |
|---|---|---|
| `main.rs` delta (DOD6 driver) | no | delta = 0, byte-identical to HEAD |
| `mod qamar;` in `lib.rs` | no | absent |
| `compile_to_exe` / `run_exe` call sites | no | absent |
| second DOD6 pipeline block | no | absent |
| `any(|_| true)` vacuous guard | no | absent |
| `ArenaToMir::instantiation_cache_keys` | no | absent |
| `move_records` / `drop_records` | header only | absent |

---

## 6. New finding — the candidate is not self-hosting for its build toolchain

Recorded here because it affects reproducibility of the artefact and was not
previously stated.

The linker and binutils used to build the candidate live in
`wtd/w64devkit/`, which is **not tracked in HEAD**:

| Item | Tracked in HEAD |
|---|---|
| `wtd/w64devkit/bin/gcc.exe` | **no** |
| `wtd/w64devkit/bin/dlltool.exe` | **no** |
| `w64devkit/**` (0 paths) | **no** |

Consequences:

- `HEAD + M1-R2.patch` alone cannot link on this host. `error: linker
  gcc.exe not found` and `error calling dlltool`.
- The toolchain is build infrastructure, not M1 source, so borrowing it does
  not alter the M1 delta. Both the control and the candidate must use the
  identical toolchain for the comparison to mean anything.
- `build.rs` does not need LLVM on this host: for an
  `x86_64-pc-windows-gnu` target it emits
  `Building for GNU target - skipping LLVM toolchain setup`, and
  `SHAHIN_LLVM_PREFIX` is irrelevant on that path. An LLVM 18.1 tree does
  exist in the working tree at
  `wtd/clang+llvm-18.1.0-x86_64-pc-windows-msvc/` and is likewise untracked.

**This is an infrastructure gap, not an M1 finding.** It is recorded so that
"M1 candidate" is not later mistaken for "reproducible from the repository
alone". Tracking or pinning the toolchain belongs to the build-infrastructure
track, not to M1.

---

## 7. What this amendment does not do

- It does not change `M1-R2.patch`, its hash, or its contents.
- It does not edit R1 or Amendment 01.
- It does not lower, raise, or reinterpret any DOD6 requirement.
- It does not import the second DOD6 pipeline block, the `qamar` wiring, or
  any external field.
- It does not touch the mixed working tree's compiler sources.

---

## 8. Open items carried forward

1. **25 vs 24 is corrected here, but the provenance of 24 is not established.**
   No artefact in the bundle carries a 24-hunk diff. If a 24-hunk extraction
   exists, it should be produced and pinned so the record shows what changed.
2. **The build toolchain is unpinned** (section 6).
3. **DOD6 4-site acceptance** remains externally blocked on the ownership of
   the second pipeline block. Unchanged by this amendment.
4. **`qamar` recovery** remains open on the External Integration track, scoped
   to the `mod qamar;` wiring plus whatever the uncommitted tree changed
   inside `wtd/src/qamar/`. Never inside the M1 candidate.

---

## 9. B.1 Golden Validation outcome (recorded after this amendment)

Run on two isolated extracted trees, `HEAD` and `HEAD + M1-R2.patch`. Full report
with hashes: `closure/b1/B1_GOLDEN_VALIDATION_REPORT.md`.

Setup gates all PASS: patch SHA matches, `git apply --check` = 0, `git apply` = 0,
HEAD baseline byte-exact over 1347 paths, delta **7 changed / 0 unexpected /
0 missing / 0 added**, byte-identical to the ratified candidate 7/7, `main.rs`
delta 0.

Golden suite is **identical** on both trees — `certification` 5/0,
`certification_test` 10/0, `golden_test` 3/0, exit 0 both sides.

Measured over the 174 programs that come from the isolated trees:

| | HEAD | M1 |
|---|---|---|
| ICE | 0 | **4** (`G-065`, `G-091`, `G-092`, `G-093`) |
| identical | — | 20 |
| any delta | — | 154 (`mir` 154, `mir_opt` 154, `llvm_ir` 106) |

Three outcomes, added here so the M1 record is not read as "validated":

5. **M1 introduces 4 internal compiler errors — open, blocking.**
   All four abort at `wtd/src/mir_to_ir.rs:954` with `M1-ABI-AUTHORITY: no
   canonical return type recorded for function …`. Root cause: M1 made
   `MirFunction::return_type` load-bearing and populated it at six sites in
   `ast_to_mir.rs`, but **no M1 hunk touches `lower_impl_method` (HEAD line 891)
   or `lower_trait_method` (HEAD line 1015)**. Both still keep only
   `mir.returns_struct` and discard the resolved return type. Exposure to
   semantically *valid* code is **not established** and is left open.

6. **The 154 MIR hash deltas are expected, not a regression.**
   `mir_hash` is the `Debug` dump of `Vec<MirFunction>`
   (`determinism.rs:77`), so adding a field perturbs every program with ≥1
   function. The 20 unchanged programs all share one HEAD `mir_hash`
   (`d751713988987e9331980363e24189ce`), the Debug rendering of an empty
   `Vec`, and that value occurs for exactly those 20. No golden was regenerated
   and none should be — re-baselining would pin a `Debug` string that was never
   an ABI contract.

7. **The certification gate is structurally blind to finding 5.**
   `run_arena_pipeline` gates MIR and IR on `parser_ok && semantic_valid`
   (`certification.rs:548`), and all four ICE programs have semantic errors, so
   `certification_golden_programs_no_ice` passes without ever reaching the
   assertion. `determinism.rs` has no such gate. Separately, the suite cannot
   detect MIR/LLVM regressions at all: all 150 corpus programs carry
   `expected_ir_hash: None`, and `tests/golden/llvm/*/expected.ll` count is 0,
   making all 15 LLVM cases vacuous passes. **CI green is not evidence for M1.**

Two scope facts recorded for the audit trail: `wtd/tests/m1_capstones/` is
**untracked at HEAD** (0 paths) and was excluded from the corpus; and an earlier
in-session reading that reported "only `G-001` differs, 0 ICE" was wrong and is
superseded by item 5.

## 10. M1-B1-FIX-01 — item 5 fixed, and two new findings (recorded after §9)

A separate, isolated fix patch was produced and the full B.1 gate re-run against the
corrected candidate. Full report with all hashes, per-program evidence, and both audit
scripts: `closure/b1/B1_FIX_01_REPORT.md`.

**Artefact.** `m1_bundle/M1-B1-FIX-01.patch`, 3740 B,
SHA256 `7DBA4B02B187E6F787DDF3AB74B78934D4B8A85A0472E4D31A62E304F13DFAF5` — 1 file
(`src/ast_to_mir.rs`), 2 hunks, **+33 / −11**, inside `lower_impl_method` and
`lower_trait_method` and nowhere else. Applies on top of the ratified artefact
(`git -c core.autocrlf=false apply -p1`, exit 0) and yields a file byte-identical to the
validated candidate tree (319122 B, SHA256 `1C3A7024895BEF…`). `M1-R2.patch` is unchanged
(26848 B, `21D35A28EFFB…`, pin re-verified) and the candidate tree differs from the M1
tree in exactly one file.

**The fix.** Both sites now perform the derivation M1 already established in
`lower_struct_method`: resolve the annotation, apply the canonical `None => Void` rule,
specialise, derive `returns_struct` from that type, and intern it into
`MirFunction::return_type`. No second authority, no default inserted to suppress the
assertion, `returns_struct` semantics unchanged (an unannotated method was already
`false`, and `Void` also yields `false`).

**Re-run, full corpus of 174.**

| | HEAD | M1 | FIX |
|---|---|---|---|
| ICE | 0 | 4 | **0** |
| identical | — | 20 | 20 (same set) |
| any delta | — | 154 | 154 |
| `mir` / `mir_opt` delta | — | 154 / 154 | **154 / 154** |
| `llvm_ir` delta | — | 106 | 103 |
| front-end (`input`..`semantic`) delta | — | 4 | **0** |

Golden suite on the FIX tree: `certification` 5/0, `certification_test` 10/0,
`golden_test` 3/0, exit 0 — identical to HEAD and M1. No golden was regenerated. The
`106 → 103` move is fully accounted: the 4 cases previously counted as differing at every
stage now produce output, three of which (`G-065`, `G-091`, `G-093`) reproduce HEAD's
`llvm_ir` exactly and one (`G-092`) differs. `106 − 4 + 1 = 103`.

**Item 5 is closed, with the gap in §9 item 5 now closed too.** §9 recorded that exposure
to semantically *valid* code "is not established". It is now established: two hand-built
trait-impl controls (`CTRL-02`, `CTRL-06`) are not broken by an undefined target type, and
they aborted at `mir_to_ir.rs:954` under M1 exactly as the corpus cases did. B1-F1 was
therefore not an artefact of the four corpus programs happening to be invalid. On the FIX
tree, 197/197 MirFunctions across 180 programs carry a canonical return type and none
panics. `G-084` and three further controls produce byte-identical IR before and after.

**Two findings added, neither of which is caused by M1 or by this fix.**

8. **The stage hashes are not reproducible (open, new).** `MirFunction` derives `Debug`
   (`src/mir.rs:507`) and holds `method_origins: HashMap<BlockId, MethodOrigin>`
   (`src/mir.rs:553`); `src/determinism.rs:77` hashes that Debug string directly, and
   `HashMap` iteration order is seeded per process. Any function with ≥2 `method_origins`
   entries — i.e. a generic function, per the field's own doc at `mir.rs:552` — is
   therefore unreproducible. Measured over 5 independent processes per tree: **2 of 174**
   programs (`G-063`, `G-096`) are unstable at `mir`/`mir_opt`/`llvm_ir`, **on HEAD as
   well as on M1 and FIX**; front-end stages are stable for all 174 everywhere. This is
   pre-existing infrastructure debt. It also invalidates single-run manifest comparison
   for those 2 programs, so §10's delta is additionally reported over the 172
   hash-reproducible programs (`identical 20 / delta 152 / mir 152 / llvm_ir 101`); both
   scopes agree on every structural claim. A first re-run appeared to show `G-096` changing
   under the fix; repeated runs showed that was sampling noise — M1 and FIX produce
   *identical sets* of hashes for both unstable programs.

9. **Half the patched pair is unexercised (disclosure, new).** An instrumented build
   (entry logging only) sweeping all 180 programs shows `lower_trait_method` is entered 6
   times (`G-065`, `G-091`, `G-092`, `G-093`, and the two new controls) and
   `lower_impl_method` **zero** times; all four corpus ICE cases route through the trait
   path. The `lower_impl_method` hunk closes the same defect class symmetrically, as
   required, but **no available test reaches it** and it is not empirically validated.
   Related: the struct keyword `ص` is not parsed (all 12 corpus programs using it report
   `المتغير 'ص' غير معرَّف`, their methods lower as free functions, and
   `lower_struct_method` is never reached), so a valid impl-method control could not be
   constructed in this dialect.

**Dispositions after this amendment.** B1-F1 **fixed**; §9 item 6 (the 154 MIR deltas)
unchanged and not disturbed; §9 item 7 (the blind gate) **still open and not addressed**
by this fix; new items 8 and 9 recorded above. Recommendation carried to the B.1 Closure
Review: submit `M1-B1-FIX-01`, but do not promote past candidate while the gate is blind
and while `mir_hash`/`mir_opt_hash`/`llvm_ir_hash` remain non-reproducible for generic
functions. Driver reachability is **not** opened by this amendment.
