# B.1 Closure Report — ORDER M1-B1-CLOSURE-02

**Scope of this order:** closure evidence for exactly two blockers, B1-F4
(deterministic MIR hash evidence) and B1-F1b (`lower_impl_method` reachability).

**Status of this report:** evidence only. No promotion, no M1 closure, no Driver
reachability, no integration sweep.

**Findings reported and deliberately not fixed** (fixing any of them is out of
scope for this order):

1. **B1-F6** — 7 evidence callers pass a fresh empty arena and/or empty lookup
   maps where the production path passes the real ones (§5.3).
2. **B1-F3** — the LLVM golden layer asserts nothing (0 of 15 cases carry an
   `expected.ll`) and the MIR layer's `to_json` omits `method_origins`,
   `return_type` and `returns_struct` (§5.4, §5.5).
3. **Coverage** — the determinism harness can exercise the defect on 2 of 174
   programs; 0 corpus programs reach `lower_impl_method` (§2.4, §4.2).
4. **Amendment acceptance criterion 6** — the proposed regression test was not
   added, because adding it presumes ratification and `determinism.rs` is
   gate-adjacent (§7).

**Contract artefacts**

| Artefact | Path | State |
|---|---|---|
| Proposed contract | `wtd/docs/compiler/decisions/M1_MIR_HASH_DETERMINISM_CONTRACT_AMENDMENT_01.md` | written **before** implementation; rev 01, then 01.1 (second source), then 01.2 (post-measurement corrections) |
| This report | `wtd/docs/compiler/decisions/B1_CLOSURE_02_REPORT.md` | new |

---

## 0. Headline result

| Item | Required | Result |
|---|---|---|
| **B1-F4** | deterministic MIR / MIR-opt / LLVM evidence | **CLOSED / VERIFIED** — 0 of 174 programs unstable over 30 independent processes; 0 previously-stable hashes changed |
| **B1-F1b** | `lower_impl_method` reachability | **CLOSED** — path proven reachable and exercised, but only by controls written in this order; the 174-program corpus reaches it **0 times** |
| **B1-F3** | can certification see the defect class? | **OPEN** — no. LLVM golden layer asserts nothing (0 of 15 cases have `expected.ll`); determinism coverage reaches 2 of 174 programs |
| **B1-F5** | struct-return codegen abort | **RECLASSIFIED** — not a codegen defect. It is a symptom of B1-F6 in the evidence callers. Production codegen is correct |
| **B1-F6** | empty-arena attestation | **OPEN, root cause identified and quantified** — one root cause behind B1-F5 and 10 corpus mis-attestations |

**Three of my own earlier conclusions were wrong and are corrected below:**
B1-F5 as a codegen bug (§5.2), the `is_void_function` map hypothesis (§5.3), and
CTRL-13 as proof of pre-existence (§4.3).

---

## 1. B1-F4 — deterministic-hash diagnosis and the proposed contract

### 1.1 The hashed value has two independent ordering axes

The certification hash covers `Vec<MirFunction>` via
`format!("{:?}", mir_functions)` (`determinism.rs:77`). A census anchored on
`MirFunction` as a *type* can only speak to ordering **within** one function. It
cannot speak to ordering **across** functions. This methodological error was
recorded publicly in amendment §11.1 rather than folded in silently.

```
Vec<MirFunction>
   /            \
Function internals      Function sequence
       |                        |
 HashMap / HashSet        required_instantiations
       |                        |
  SOURCE 1                  SOURCE 2
```

### 1.2 Source 1 — `MirFunction::method_origins`

`pub method_origins: HashMap<BlockId, MethodOrigin>` was the only unordered
collection reachable from `MirFunction` (26 local types reachable, 1 map,
0 ordered collections; `MoveData::place_map` is not reachable). It is
**functional, not merely evidential**: `arena_to_mir.rs:1739` iterates it and
`functions.push(concrete_fn)` at `:1789` appends in that order, so the emitted
LLVM IR order varies too. Present identically on HEAD, M1 and FIX.

*Architectural representation chosen:* `BTreeMap`. Rejected alternative: a
hand-written canonical serializer, because it would fix the hash while leaving
`arena_to_mir.rs:1789` emitting in arbitrary order.

### 1.3 Source 2 — `required_instantiations` at the emission site

`required_instantiations: HashMap<String, HashSet<Vec<ShahinType>>>`
(`ast_to_mir.rs:71`) is iterated at `:568-572` to build the `req_inst` vector,
and the loop body pushes onto `functions` (`:579`). Both levels iterate in
per-process `RandomState` order, so the order of the emitted `MirFunction`s —
and therefore `mir_hash` and the IR order — varied between processes for any
program with more than one instantiation.

`G-096` is the minimal witness: `دالة هوية<T>` instantiated at `42` and
`"مرحبا"` gives a 2-element set, i.e. a real 2-value permutation.

*Attribution is behavioural, not correlational:* `G-096` yields the **same two**
hash triples on the un-amended FIX tree and on the change-1-only tree
(`5c695ad9e8`/`c84fb75660`/`c06db97e68` vs `7f8ba1c1bc`/`35fcf2437a`/`217df18f8b`).
Change 1 therefore neither fixed nor perturbed it. `G-063` went stable under
change 1 alone.

*Fix chosen at the consumption site, not the storage site.* The contract is
"any order reaching `functions.push` and affecting the hashed/emitted
`Vec<MirFunction>` must be deterministic". Fixing the consumer avoids dragging
in constraints such as the absence of `Ord` for `ShahinType`. Emission order is
now by function name, then by the type-argument vector.

*Sort key justification, pinned as evidence rather than asserted.* The
acceptance standard is **not** "Debug is usually deterministic". It is: the
canonical key itself has no reachable unordered component capable of introducing
process-seeded ordering. The census is run with a **positive control** — pointed
at `MirFunction` on the un-amended tree it must find `method_origins`; pointed at
the canon tree (now `BTreeMap`) it must find 0; the subject, from `ShahinType`,
must find 0. All three pass. The full payload inventory of the 4 reachable types
is enumerated in the evidence rather than reported as a count of zero.

`specialized_functions` (`:439-443` snapshot) is deliberately untouched. Evidence
rather than assumption: the identifier has 6 occurrences tree-wide — declaration,
initialisation, two comments, two `insert`s — with **no `.iter()`, no `.keys()`,
no `.values()`, and no read at all**. Its insertion order cannot reach output
ordering or hashed state.

### 1.4 Non-disruption

A map or set of 0 or 1 element has no order to vary, so both changes are no-ops
for every program that was already reproducible. Any program they do reorder was
already unstable. This is the claim Q2 tests, and Q2 is decisive.

---

## 2. B1-F4 — repeated-execution evidence

**Protocol.** Each candidate tree is driven by a probe binary that runs
`shahin::determinism::run_determinism_pipeline` — the same entry point the gate
uses — once per program, with the whole corpus in one process per pass, and
**30 independent processes per tree**. In-process looping cannot detect a
per-process `RandomState` defect, so independence is the instrument.

### 2.1 Two evidence-integrity defects found and fixed before any result was trusted

**(a) Stale manifests.** The first completed run produced 15 manifests. All of
them predated the binaries that claimed to produce them, and
`probe_headcanon.exe` (08:50:18) predated the source edit it was supposed to
contain (08:52:45) — it was built before change 2 existed. The evidence looked
complete and was worthless. The driver now refuses to emit a manifest unless the
binary is strictly newer than every `.rs` file in the tree it represents, and
writes a `.prov` sidecar naming the exact binary (sha256 + build time) behind
every manifest. The verifier independently re-checks staleness from those
sidecars: 120 manifests, 0 stale.

**(b) The baseline was not independent either.** The pre-existing `fix` baseline
used a different probe binary and a **constant** label, so labels could not
prove process independence. It was rebuilt with the matched driver, and the pass
count raised from 5 to 30 throughout. At K=5 a 2-element permutation has a 1-in-32
chance of a false pass per program; at K=30 that is ~1 in 10⁹.

### 2.2 A verifier whose most important output could never be non-empty

The original `verify_canon.py` computed its headline claim as
`unstable_in_canon ∩ unstable_in_fix`. The first set is **empty whenever the fix
works**, so that intersection is empty unconditionally: the line reporting
"programs that were unstable in FIX and are now stable in canon" was structurally
incapable of reporting anything, and printed `(none)`. An independent
reimplementation was written from scratch rather than patched, and it also caught
a path bug that silently skipped all 120 provenance sidecars.

### 2.3 Results — all checks pass

```
0. PASS INDEPENDENCE + PROVENANCE
   canon / fix / head_canon / m1_canon : 30 passes each, 30 distinct labels,
   one identified binary per tree, 0 stale manifests

1. Q1  REPRODUCIBILITY  (canon tree, full corpus, 30 independent processes)
   [PASS] corpus size is 174
   [PASS] 0 unstable programs in canon
   programs x stages compared: 174 x 7 = 1218

2. Q2  INVARIANCE  (canon vs un-amended FIX)
   FIX tree: 174 programs, 2 unstable
      G-063.sha   llvmir=2 distinct, mir=2 distinct, miropt=2 distinct
      G-096.sha   llvmir=2 distinct, mir=2 distinct, miropt=2 distinct
   [PASS] all 174 programs comparable
   stage-value comparisons (previously-stable, now-stable): 344
   [PASS] 0 previously-stable mir/mir_opt values changed
   FIX-unstable -> canon-STABLE:
      G-063.sha  mir     was 8353f6e51928,a1ca5691e355 -> now 8353f6e51928f01a...
      G-063.sha  miropt  was 9c0e6c6cfbb2,f8dd26b59930 -> now f8dd26b59930ca2c...
      G-096.sha  mir     was 5c695ad9e88e,7f8ba1c1bc74 -> now 7f8ba1c1bc741c91...
      G-096.sha  miropt  was 35fcf2437a30,c84fb7566070 -> now 35fcf2437a30bd99...
   [PASS] exactly the 4 known-unstable (program, stage) pairs became stable

   FALSIFICATION CONTROL -- can this harness see the defect at all?
     un-amended FIX tree, 30 passes : 2/174 programs unstable
     canonical tree,      30 passes : 0/174 programs unstable
   [PASS] harness DETECTS the defect in the un-amended tree
   -> the affected surface this corpus can exercise is 2 of 174 programs (1.1%)

3. REQ 6  G-063 / G-096 reproducible on the HEAD and M1 candidates
   [PASS] head_canon  2 programs, 0 unstable
   [PASS] m1_canon    2 programs, 0 unstable

RESULT: ALL CHECKS PASS (0 failed checks)
```

The falsification control is the load-bearing part. A harness that reported
"0 unstable" everywhere would make Q1's zero meaningless. The same harness, same
pass count, same protocol still finds the defect in the un-amended tree, so the
zero in the canonical tree is a real absence rather than blindness.

### 2.4 Verdict, with its coverage stated honestly

B1-F4 is **CLOSED / VERIFIED** as a determinism property: the two identified
sources are the only ones reachable, and with both fixed the hash is
deterministic across independent processes while every previously-deterministic
value is preserved byte-for-byte.

But the coverage is thin and must not be conflated with the property: **only 2 of
174 corpus programs (1.1%) can exhibit this defect at all.** 172 of 174 could not
have failed regardless of the fix. This is a coverage fact about the corpus, and
it belongs to B1-F3, not to B1-F4.

---

## 3. Golden / certification suite on the canon tree

Amendment acceptance criterion 1 — the suite must pass **with no baseline
regeneration**:

```
certification_tests  5 passed; 0 failed
certification_test  10 passed; 0 failed
golden_test          3 passed; 0 failed
EXIT=0
```

No baseline was regenerated, and none was needed: `MirFunction::to_json`
(`mir.rs:1404-1415`) emits only name, entry, param_count, locals, blocks,
is_entry — no `method_origins`, no `returns_struct`, no `return_type` — and 0
golden baseline files embed a mir or ir hash.

---

## 4. B1-F1b — `lower_impl_method` reachability

### 4.1 The path is reachable; the original finding was a keyword error

Dispatch is on token kind. `تطبيق` → `ImplTrait` → `parse_impl_trait_statement`
→ `lower_trait_method`. `تنفيذ` → `Token::Impl` (`lexer.rs:371`) →
`parse_impl_statement` → `ImplStatement` → **`lower_impl_method`**. All six
earlier controls used `تطبيق`, so the "0 executions" finding was a
keyword-selection error, not an unreachable path. The struct keyword is `هيكل`
(`lexer.rs:355`) — not `ص`, and not `struct`.

No grammar was changed and no production semantics were modified to make the path
reachable.

### 4.2 Executed evidence, with the invalid controls removed

A 188-program sweep (`reach.tsv`) initially appeared to show 6 programs entering
`lower_impl_method`. **Three of those are not valid evidence.** CTRL-07/08/09 use
the English word `struct`, which is not a keyword; they carry the semantic error
`المتغير 'struct' غير معرّف` and reach the lowering path only because that
harness lowers unconditionally despite semantic failure. Re-checked through a
harness that refuses to lower a program failing semantic analysis:

| control | source | semantically valid | gate IR | `lower_impl_method` | `return_type` |
|---|---|---|---|---|---|
| CTRL-10-haykal-annotated | `هيكل نقطة{x: عدد}` + `تنفيذ` | yes | produced | reached | `TypeId(0)`, 4128 B |
| CTRL-11-haykal-unannotated | same, no annotation | yes | produced | reached | `TypeId(10)`, 3682 B |
| CTRL-12-haykal-struct-return | `-> صندوق` | yes | **panics** | reached | `TypeId(14)`, `returns_struct=true` |
| CTRL-07/08/09 | `struct` (not a keyword) | **no** | none | reached only via failed-semantics lowering | — |
| CTRL-13-trait-struct-return | trait path | **no** | none | — | — |
| CTRL-14-struct-block-method | `هيكل` + method in block | yes | produced | `lower_struct_method` | populated, 3900 B |

So the honest count of **semantically valid** programs reaching
`lower_impl_method` is **3** (CTRL-10, 11, 12), of which CTRL-12 panics in
codegen, leaving **2** with a complete clean evidence chain.

**Coverage statement, stated plainly:** the entire 174-program corpus reaches
`lower_impl_method` **0 times**. `lower_trait_method` is reached by 4 corpus
programs (G-065, G-091, G-092, G-093); `lower_struct_method` by 0. Across the
188-program sweep, 209 of 209 MirFunctions had `return_type` populated, 0
missing. B1-F1b is closed as *reachable and exercised*, but its evidence rests
entirely on controls authored in this order — it is not pre-existing coverage.

### 4.3 Correction: CTRL-13 does not prove the struct-return abort is pre-existing

This order earlier claimed that CTRL-13, exercising the trait path untouched by
FIX-01, aborted identically and therefore proved the abort pre-existing. CTRL-13
fails semantic analysis and is not valid evidence. That specific proof is
withdrawn. Pre-existence is instead established in §5.2 by a stronger argument:
the same abort occurs with the compiler's own production arena supplied.

---

## 5. The separation the closure decision needs

### 5.1 B1-F4 — deterministic MIR / MIR-opt / LLVM evidence

**CLOSED / VERIFIED.** See §1 and §2. 0 of 174 unstable over 30 independent
processes; 0 previously-stable values changed; falsification control confirms the
harness can still see the defect; reproducible on the HEAD and M1 candidates.
Coverage caveat: 1.1% of the corpus can exercise it.

### 5.2 B1-F5 — the struct-return abort is not a codegen defect

**RECLASSIFIED.** The production path is correct:

```rust
// main.rs:1827  (old pipeline)
generate_ir_from_mir(&mir_functions, "mir_module",
                     &mut sema,                    // the REAL populated arena
                     &arena_inst_struct_types,     // real
                     &arena_fn_ret_types)          // real
// main.rs:2345  (arena pipeline) -- same, with sema_arena and the real snapshots
```

Given that arena, **CTRL-12 generates IR successfully**
(`1898328e8f7cac37…`) where the gate panics. The abort message — "canonical
return type TypeId(14) does not resolve to a semantic type" — is precisely what an
empty arena produces. Struct-returning methods compile. The abort is an artefact
of the evidence callers, not of codegen.

**B1-F5 and B1-F6 are one defect with one fix site.**

### 5.3 B1-F6 — what `llvm_ir_hash` actually proves

A four-config probe held the MIR, the analyzer constructor and the module name
fixed and varied only the two omitted inputs:

| config | arena | both lookup maps |
|---|---|---|
| **A** the gate's own call | fresh empty | empty |
| **A′** replication of A | fresh empty | empty |
| **B** | fresh empty | real |
| **C** | the arena the program populated | real |

```
A  == A'   41/41  (100%)   replication fidelity confirmed against the real gate
A' == B    41/41  (100%)   the two EMPTY MAPS change nothing
B  == C    31/41  ( 76%)   the EMPTY ARENA changes the IR for 10 programs
A  == C    31/41  ( 76%)
```

Attribution of the 10 divergent programs: **10 caused by the empty arena alone, 0
by the maps, 0 by both.** The affected programs are exactly the struct- and
parameter-typed ones: `G-043`, `G-086`, `G-110`, `golden/{parser,mir}/struct`,
`golden/llvm/{mut_ref_all_types,mut_ref_param,mut_ref_struct,ref_param,struct}`.

**This refutes the hypothesis I formed from reading the code.** `function_return_types`
has one consumer (`mir_to_ir.rs:5703`) whose `None` branch is `false`, so an
empty map makes non-builtin void functions look non-void — but measured over 41
programs that changes **nothing**. The maps are inert; the arena is the whole
story. Code reading predicted the wrong variable, and only measurement settled it.

**Net position of the gate's LLVM evidence over the 174-program corpus:**

| | count | share |
|---|---|---|
| programs in corpus | 174 | 100% |
| gate produces `llvm_ir` at all | 41 | 23.6% |
| …and it equals faithfully generated IR | 31 | 17.8% of corpus |
| …and it differs from faithful IR | 10 | 5.7% of corpus |
| gate has no `llvm_ir` evidence whatsoever | 133 | 76.4% |

**The affected caller set** — 2 production callers correct, 7 evidence callers wrong:

| caller | arena | struct types | return types |
|---|---|---|---|
| `main.rs:1827`, `main.rs:2345` (production) | real | real | real |
| `determinism.rs:104` | **fresh empty** | real | real |
| `fuzzer.rs:457` | **fresh empty** | real | real |
| `fuzzer.rs:483` | real | **empty** | **empty** |
| `certification.rs:497` (`run_old_pipeline`) | **fresh empty** | **empty** | **empty** |
| `certification.rs:571` (`run_arena_pipeline`) | **fresh empty** | **empty** | **empty** |
| `regression_harness.rs:388`, `:498` | **fresh empty** | **empty** | **empty** |

Not fixed: changing what the gate passes is a change to certification semantics
and is forbidden in this order. It is reported as a single root cause with a
single fix site, not as eight defects.

### 5.4 B1-F3 — can certification see the defect class?

**OPEN. No.** Two independent forms of blindness:

1. **The LLVM golden layer asserts nothing.** 0 of 15 LLVM golden cases contain
   an `expected.ll`. `golden_regression_llvm_tests` passes in 0.03 s because it
   compares nothing. The `mir` layer is nearly as weak: it asserts
   `expected.mir.json` built from `to_json()`, which omits `method_origins`,
   `returns_struct` and `return_type` — precisely the state M1 exists to produce.
2. **The determinism layer's reach is 1.1%.** 2 of 174 programs can exercise the
   nondeterminism defect. A regression in the other 172 would be invisible to
   the same harness that just proved itself capable of detecting the defect.

So: the determinism *property* is verified, and the certification *coverage* that
would make the property protective is not. Both statements are true, and only the
first is B1-F4.

### 5.5 Golden coverage — how many LLVM cases are real

**Zero.** Of 15 LLVM golden cases, 0 have an `expected.ll`, so none compares IR.
No golden file embeds a mir or ir hash. Every green result in the LLVM layer is
vacuous with respect to LLVM IR content.

---

## 6. Exact files changed

**In the repository (`A:\wtd`): one new file, no modified source.**

| file | status |
|---|---|
| `wtd/docs/compiler/decisions/M1_MIR_HASH_DETERMINISM_CONTRACT_AMENDMENT_01.md` | new (proposed contract, written before implementation) |
| `wtd/docs/compiler/decisions/B1_CLOSURE_02_REPORT.md` | new (this report) |

**The two source changes are NOT landed in `A:\wtd`.** They exist only in the
measurement trees, so the repository compiler is byte-unchanged by this order:

| tree | base | `mir.rs` | `ast_to_mir.rs` |
|---|---|---|---|
| `canon` | M1-B1-FIX-01 | `method_origins: BTreeMap<BlockId, MethodOrigin>` (`:553`) | canonical emission order (`:568-579`) |
| `m1_canon` | M1 | same (`:553`) | same |
| `head_canon` | HEAD | same (`:541`) | same |
| `fix` | M1-B1-FIX-01, un-amended | control | control |

**Evidence tooling** (outside the repository, under the closure scratch
directory): `f4_sortkey_proof.py` (census with positive control),
`run_stab_canon.py` (driver with the staleness guard and `.prov` sidecars),
`run_full_b1f4.py`, `verify_q2.py` (independent verifier), `probe_f6/` (the
four-config arena probe), `an_f6.py`, `an_f6b.py`, `an_ctrl.py`, `reach.py`.

Landing the fix is a separate, explicitly authorised step.

---

## 7. Proof that ratified and golden artefacts are untouched

```
=== ratified M1 artefact ===
  M1-R2.patch  bytes=26848
  sha256=21D35A28EFFBC5C600EE756A748EB5DD234E1DA68088C7DCC048CF2A326D7E7C
  expected =21D35A28EFFBC5C600EE756A748EB5DD234E1DA68088C7DCC048CF2A326D7E7C
  MATCH=True

=== separate fix artefact ===
  M1-B1-FIX-01.patch  bytes=3740
  sha256=7DBA4B02B187E6F787DDF3AB74B78934D4B8A85A0472E4D31A62E304F13DFAF5

=== working tree (git diff --name-only HEAD, authoritative) ===
  HEAD   7d0ac19f06b64c7a2d0da6d438fcfb022169f189
  stashes: 2   (unchanged)
  tracked files modified vs HEAD : 79
      under wtd/src               : 44
      under wtd/tests             : 11
      elsewhere                  : 24
  untracked paths                : 137
      of which under wtd/docs/compiler/decisions : 41
      created by THIS order      : 2
  every one of the 79 is pre-existing, carried in from earlier orders

=== the gate / hashing files vs HEAD ===
  wtd/src/certification.rs         unmodified=True
  wtd/src/determinism.rs           unmodified=True
  wtd/tests/certification_tests.rs unmodified=True
  wtd/tests/golden_programs.rs     unmodified=True
  wtd/src/mir.rs                   modified=True   <- pre-existing, characterised below
  wtd/src/mir_to_ir.rs             modified=True   <- pre-existing
  wtd/src/ast_to_mir.rs            modified=True   <- pre-existing, characterised below
  wtd/src/arena_to_mir.rs          modified=True   <- pre-existing
```

### 7.1 The fix is provably not in `A:\wtd`

Two of the four files above are exactly the files this order's fix edits, so
"pre-existing" is a claim that had to be tested rather than asserted. Tested
directly, per file:

| file | working-tree diff | lines naming `method_origins` | `BTreeMap` | `sort_by` |
|---|---|---|---|---|
| `wtd/src/mir.rs` | +105 / −0 | **0** | **0** | **0** |
| `wtd/src/ast_to_mir.rs` | +97 / −9 | **0** | **0** | **0** |

The two edits this order made are, in full:

```rust
// mir.rs:553      the only type-level edit
pub method_origins: HashMap<BlockId, MethodOrigin>
pub method_origins: std::collections::BTreeMap<BlockId, MethodOrigin>

// ast_to_mir.rs:568-579   the only consumption-site edit: canonical sort, then push
```

Neither string appears anywhere in the working-tree diff of either file. The
global check agrees: **0** diff lines matching `method_origins` or `BTreeMap`
across the whole working tree.

What those pre-existing modifications actually are:

* `mir.rs` (+105 / −0) — M5/RES-5 borrow-provenance work: `MirBorrowFact`,
  `MirMoveRecord`, canonical `FactId` provenance.
* `ast_to_mir.rs` (+97 / −9) — M1-ABI-AUTHORITY / A.2, materialising the resolved
  canonical return type onto the `MirFunction` (`mir.return_type = Some(...)`).
  This is M1's own work and is exactly why `rt.rs` compiles against M1 and FIX
  but fails against HEAD.
* `arena_to_mir.rs` (+7141 / −2580) — large, unrelated. Its
  `required_instantiations` mentions are a different type entirely
  (`RequiredInstantiation` in a pushback tract), not the
  `HashMap<String, HashSet<Vec<ShahinType>>>` of `ast_to_mir.rs:71`, and this
  order does not touch this file at all.

No commit, reset or stash was performed at any point in this order.

The certification gate was **not** modified. `test_determinism_identical_runs`
(`determinism.rs:155-167`) remains as it was, and the regression test proposed in
amendment acceptance criterion 6 was **deliberately not added** — adding it would
presume ratification, and `determinism.rs` is gate-adjacent. It remains an
outstanding follow-up.

---

## 8. Recommended B.1 closure position

B1-F4 and B1-F1b are closable on this evidence. B.1 as a whole should **not** be
closed on determinism alone: B1-F3, B1-F5 and B1-F6 remain open, and B1-F6 is now
understood well enough to be a single well-scoped fix (thread the real arena and
the real maps through the 7 evidence callers) rather than an open-ended
investigation.

Newly required before the coverage contract can be judged:

1. Real `expected.ll` baselines for the 15 LLVM golden cases, so the LLVM layer
   asserts something.
2. Extend `MirFunction::to_json` to carry `method_origins`, `return_type` and
   `returns_struct`, so the MIR layer can see the state M1 produces.
3. Corpus programs that reach `lower_impl_method` and `lower_struct_method`
   (currently 0 each), so B1-F1b does not rest solely on controls written to
   satisfy it.

Driver reachability, the integration sweep and the M1 closure review remain
**LOCKED** pending this review.
