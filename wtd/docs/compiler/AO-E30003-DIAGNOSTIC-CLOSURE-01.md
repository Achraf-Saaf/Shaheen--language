# AO-E30003-DIAGNOSTIC-CLOSURE-01 — closure report for the limited `E30003` diagnostic implementation

*Status:* implementation done, **one part of the contract disproved by measurement and reverted**.
*Authority:* the owner's ruling of this session ("ابدأ التنفيذ المحدود الآن وفق هذه الضوابط").
*Predecessors:* `AO-OWNERSHIP-SIGNATURE-KEY-01` (F3 closed), `AO-E30003-DIAGNOSTIC-CONTRACT-01`.
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · HEAD `df1efa2` · no `git add/commit/reset/stash`.

---

## 1. Production changes (all of them)

| # | file | change |
|---|---|---|
| 1 | `src/diagnostic.rs` | new `OWN_MISSING_SIGNATURE = ErrorCode::ownership(10)` → **E30010**; new `SEM_UNKNOWN_FUNCTION = ErrorCode::semantic(14)` (E20009 is taken by `SEM_MISSING_RETURN_VALUE`) |
| 2 | `src/semantic/diagnostics.rs` | two new `SemanticErrorType` variants: `OwnershipSignatureMissing`, `UnknownFunction` |
| 3 | `src/semantic/mod.rs` (`add_error`) | both variants map to their codes |
| 4 | `src/semantic/mod.rs::validate_ownership_signatures` (`:3130`) | the whole-program registration gap now reports **E30010** instead of E30003 |
| 5 | `src/semantic/mod.rs::analyze_call_expression` (`None` arm) | a call whose name has no signature reports **E30010** with a *true* message ("no signature registered for this name") — **no "unknown function" claim** (see §3) |
| 6 | `src/error_reporter.rs` | arms for the two variants (E014 "دالة غير معروفة", E300 "توقيع ملكية مفقود") |

`SEM_UNKNOWN_FUNCTION` (E20014) exists and is compiled but **no code path emits it** (see §3).
Guard 0 (cascade suppression) was implemented, measured as unreachable in this phase, and **removed** — no dead code shipped.

## 2. Code meaning, before → after

| code | before | after |
|---|---|---|
| `E30003` (`OWN_USE_AFTER_MOVE`) | shared by "use after move" **and** "missing ownership signature" | **only** "use after move" (pinned by T8) |
| `E30010` (`OWN_MISSING_SIGNATURE`) | did not exist | "the ownership signature table has no entry for this name" — a statement that is true at the emitting site unconditionally |
| `E20014` (`SEM_UNKNOWN_FUNCTION`) | did not exist | defined for the proposed resolution diagnostic; **not emitted** (see §3) |

Measured effect on `comprehensive_test.sha` (the file that carried 60 `E30003`):

| code | before | after |
|---|---|---|
| E30003 | 60 | **21** |
| E30010 | 0 | **39** |

The 39 were names with no signature; the remaining 21 are genuine ownership errors. **No message-count goal was used**: the split is by *cause*, and the total diagnostic count is unchanged.

## 3. The disproved part: the per-call "unknown function" claim

The contract's guard 3 required emitting "unknown function" when the name is known to no
registry. Implementation + measurement disproved its safety:

* the per-call site runs in a phase where the name can belong to a function that **does
  exist** but is invisible there. Measured counterexample: `src/stdlib/خيوط.sha` declares
  `خارجي دالة خيط_عدد() -> عدد` and calls it; with the guard-3 code the compiler printed
  *"الدالة 'خيط_عدد' غير معروفة"* — **a false claim about the user's program**, violating
  the owner's non-negotiable condition 2.
* the witness sets (`discovered_functions`, `pre_registered_functions`,
  `function_return_types`, scope bindings) were all extended and **all four were empty**
  for that name at that moment — the declaration is unreachable from this phase (that file
  also has 3 parse errors, so the declaration never became an `ExternStatement`).
* guard 0 (suppress the claim when the parse phase errored) was implemented twice and
  **never fired**: the diagnostic is produced before the driver's cascade point, so the
  parse information is not available where the decision would have to be made.

**Decision taken:** the claim shipped is the one that is provably true at that site — "no
signature registered for this name" (E30010) — and behaviour (accepted/rejected) is
unchanged for every measured case. `E20014` remains defined for a future package that can
decide existence in the phase that owns the information.

## 4. T1–T8 results (shipped behaviour)

`tests/e30003_diagnostic_cells.rs` — **6 passed / 0 failed / 0 ignored** (T2 and T7 share
one cell).

| test | expectation | result |
|---|---|---|
| T1 unknown name | no "unknown" claim; E30010; still rejected | **PASS** |
| T2/T7 normal binding | Accept; no ownership diagnostic | **PASS** |
| T3 declared-but-unregistered | no "unknown" claim; not accepted | **PASS** (measured: a well-formed extern *does* get a signature, so there is no gap to report — the negative assertion is the right one) |
| T4 suffix variant | no "unknown" claim; E30010; not accepted | **PASS** |
| T6 parse-broken definition | no conflicting claim; the parse diagnostic is the one reported | **PASS** |
| T8 use-after-move | still E30003, not E30010 | **PASS** |

The five cells of `tests/ownership_signature_key_cells.rs` (F3 boundary) remain green.

## 5. Regression status, and two environment facts I must report

* `cargo test --lib` with a temp directory **inside** the repo: **30 failed** = the 28-name
  baseline **plus my own two resolver tests**
  (`qamar::compile::tests::rejects_a_directory_that_only_looks_like_a_toolchain`,
  `reports_an_empty_search_as_none`). They fail because their temp dir now sits under
  `A:\wtd\wtd\target\tmp`, so the resolver's ancestor walk finds the project's real
  toolchains — an artefact of the temp location, not of this change.
* with `TMP=%LOCALAPPDATA%\Temp`: **36 failed** (28 baseline + 8), and the reason is the
  same class plus additional tests that are sensitive to the temp location.
* **The 28-name baseline itself is intact in both runs** (verified by name-by-name diff).
* The cause is a side effect of `AO-ENV-TOOLCHAIN-01`: its resolver walks *ancestors*, so
  any temp directory inside the workspace makes "empty search" tests non-empty. **Fix
  owned by that package:** point those two tests at a directory with no toolchain ancestor
  (e.g. a `tempdir` under `%LOCALAPPDATA%`) or bound the walk to explicitly configured
  roots. Recorded as an open item, not silently accepted.
* `TMP` must be set to a writable path: `A:\Temp` is denied in this environment, and the
  linker fails with "Cannot create temporary file in A:\Temp".

## 6. Unresolved / not claimed

1. **No "unknown function" diagnostic shipped.** The user-visible improvement the contract
   wanted (a resolution message instead of an ownership message) is **not delivered**;
   what shipped is the honest signature-gap wording under its own code.
2. **C4's four sub-causes are still one class.** The default-argument expression, the
   closure-typed parameter, the method-call syntax (`دائرة جديد(5)`) and the standalone
   extern were not individually diagnosed.
3. **C2 (56 space-split definitions)** remains a parser-owned cause; the semantic layer
   makes no claim about it now, but no parser-level diagnostic was added in this scope.
4. **Guard 0 is not implemented.** The condition the owner attached to it (suppress only
   the unreliable diagnostic) cannot be met at the site that has the information.
5. **No corpus sweep was run** for this change (forbidden by the scope). The 60 → 21/39
   measurement is one file, not a corpus figure.
6. The two lib tests above are red in the current temp configuration.
