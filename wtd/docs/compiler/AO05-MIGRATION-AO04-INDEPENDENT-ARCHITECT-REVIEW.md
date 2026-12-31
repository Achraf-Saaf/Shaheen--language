# AO05 — Independent Architect Review of AO04

**Authority:** Architect · **Mode:** READ-ONLY REVIEW · **Status:** AUTHORIZED
**Date:** 2026-10-10 · **Import gate:** CLOSED
**Reviews:** AO04 "Migration Plan & Evidence Remediation" and its companion artifacts, against their actual bytes.

> This review recomputed every identity and count it relies on. Nothing was imported, staged, copied, built,
> tested, committed, pushed, or mutated. No candidate file, live worktree, backup, index, branch, tag, or remote
> setting was changed. Only this document was created.

---

## 1. Inputs inspected (with re-verified byte hashes)

Ten required inputs (the deliverable list plus the two companion manifests actually cited):

| # | Artifact (in `A:\shahin-migration-20261010\prepare\`) | Bytes | SHA-256 (recomputed this session) |
|---|---|---:|---|
| 1 | `AO04-MIGRATION-PLAN-EVIDENCE-REMEDIATION.md` | 13,186 | `5B968AF03E404B87C5C5CF74B22FE19C90A1AED6A75255B6F3F24E9E042F72A3` |
| 2 | `AO04-ARTIFACT-HASHES.tsv` | 1,930 | `7229A97F…` (self-referential row excluded by the file's own note) |
| 3 | `ROLLBACK.md` | 5,482 | `8CA158ECFDFF45FEDEF66433B4C501EE17DEC78964BA064B544CCB5E0F6C7DC8` |
| 4 | `COMMIT-SEQUENCE.md` | 11,085 | `569D53E243BD7FE9C228A6FFDD8C8B7D4E0D5B7E8450D3E01A398205F30D91C4` |
| 5 | `AO04-PROPOSED.gitattributes` | 823 | `B668B00D9C678E13B6AFD6E933749530EFABB63948942DB8A9C2671ECAA6F97A` |
| 6 | `AO04-MANIFEST-BLOB-IDS.tsv` | 284,425 | `6E1D3EFE4CB76E3091C626FEBF065FEDD4842EACB9A58501DF59B4AE8C97BC03` |
| 7 | `AO04-STAGING-PATHSLIST.nul` | 69,081 | `EE5BAA807911E50B81F2A2DFCADC7752892C8E4912D80BDC0A6ADD51A69B3911` |
| 8 | `AO04-SUPERSEDED-EVIDENCE-INDEX.md` | 1,901 | `C0137460A6744FFDE847BF4D51D239B93F40D0D7C77B239000A5E5A9D6B9060F` |
| 9 | `AO03-INCLUDE-GAPS-CORRECTED.txt` | 856 | `BE00243B7F587E3C2482EB11433922106104653D599BE174B79E70E9771DD982` |
| 10 | `AO04-SETTINGS-VERIFICATION-CHECKLIST.md` | 3,264 | `3A20812ABB5FBD72C9F229BB43A85475847A9BEAF833EEE5822430F1BD6DC531` |

`AO04-ARTIFACT-HASHES.tsv` is internally complete and correct: **16/16 recorded SHA-256 values recomputed, 0
mismatches.** Inputs 1–10 match the values recorded there (`PRESERVED_UNCHANGED` rows also re-hashed: 0 diffs).

Companions read for cross-reference: `AO04-IDENTITY-RECORD.txt` (4,675 B), `MANIFEST-INCLUDE.tsv` (1,697 rows),
`MANIFEST-EXCLUDE.tsv` (292 rows), `AO03-CHECK-IGNORE.txt`, `AO03-INCLUDE-GAPS.txt`, `AO03-INDEPENDENT-REVIEW-big-pickle.md`,
`ABSOLUTE-PATHS-FOUND.txt` (98 lines), `PHASE-E-PREPARATION-REPORT.md`, and the two accepted reports' addenda.

### Method (all read-only)

- Recomputed SHA-256 with `Get-FileHash`; recomputed Git blob OIDs from raw bytes with an independent SHA-1
  implementation (`blob <len>\0<content>`) and, as a control, with `git hash-object --path=…` inside a throwaway
  attributes fixture (`core.autocrlf=false`).
- Read trees with `git ls-tree`/`git rev-parse`; rebuilt the import root tree with `git mktree --missing` (object
  DB of a pre-existing scratch only; no index, no `add`, no `write-tree` on the project).
- Probed git's real `text=auto` classification with four synthetic files in a throwaway fixture.
- Verified the ignore rule with `git check-ignore --stdin` in a fixture whose `.gitignore` blob equals the
  candidate's (`291ebc4c…`).
- **No** project index or worktree was modified. Temporary verification files (a probe dir and two path lists)
  live only under the OS temp directory; the candidate and live tree were never written.

---

## 2. Required review area 1 — Rollback logic and exact pre-import tree assertion

**Assertion under test:** "a rollback is successful iff the resulting `HEAD^{tree}` equals the pre-import tree
`6ab167cced7d66753d015b0d7de046119a067db7`" (`ROLLBACK.md` §0).

**Verification.** From the mirror `A:\shahin-migration-20261010\inspection\shahin-language.git`:

```
refs/heads/main                    = 754c05479caa04502a05fa61f1dcc8a43e2cdcb2
rev-parse 754c054^{tree}           = 6ab167cced7d66753d015b0d7de046119a067db7   ✔ matches
ls-tree -r 754c054 | count         = 30
```

The pre-import tree assertion is **correct**. The commit-1 `git rm` list in `COMMIT-SEQUENCE.md` covers **all 30**
site paths (0 uncovered), so commit 1 yields the empty tree `4b825dc642cb6eb9a060e54bf8d69288fbee4904`
(recomputed independently as SHA-1 of `"tree 0\0"`). The import ledger is therefore:

```
754c054 (tree 6ab167cc) → commit1 remove site (tree 4b825dc) → commit2 import candidate+.gitattributes (tree cc447f)
```

**Option A (revert; preferred) — append-only remote recovery.** `git revert --no-edit <import> <site-removal>`
creates **two new commits**; history is extended, never rewound; the tip *tree* returns to `6ab167cc` because
revert(import) restores commit-1's tree (`4b825dc`) and revert(site-removal) restores `754c054`'s tree
(`6ab167cc`). The only overlapping path across the two commits is `.gitignore` (site version removed in commit 1;
candidate version added in commit 2); sequential reversal removes then re-adds it with no conflict. This is a
sound **design claim** (the import has not been executed, so it cannot be run-tested); it is correctly guarded by
the mandatory `HEAD^{tree} == 6ab167cc` check. **Distinction:** this restores the *remote tree* while `main`'s tip
pointer advances past `754c054` — readers see the full site → import → revert history.

**Option B (plumbing; belt-and-suspenders) — exact local tree restoration.** `git read-tree 6ab167cc` writes the
index to *exactly* that tree, so the next commit's tree is `6ab167cc` **by construction**, independent of the
working tree. This is the exact-tree guarantee. **Distinction:** it sets the index, not the working-tree files, and
still produces an append-only commit (a new commit on `main`), not a pointer rewind; rewinding the branch pointer
to `754c054` would require a force-push, which `ROLLBACK.md` correctly forbids.

**Defect (F-03):** Option B's script as written (`ROLLBACK.md:56–63`) does **not** create the branch it later
pushes: it runs `git checkout main`, `git read-tree …`, `git commit` (committing onto `main`), then
`git push -u origin rollback/restore-site` — a local branch that does not exist, so the push fails. It is
fail-safe (no remote mutation occurs before the failed push), and Option A is correct and is the documented
preferred path, but Option B is not runnable as written. See finding register.

---

## 3. Required review area 2 — Reconcile trees, attributes, blob manifest, staging list

Every hash was reproduced **from the artifacts themselves**, not trusted from prose:

| Object | Value | Independent verification |
|---|---|---|
| Candidate tree (1,697 paths) | `77c59817db0c796ab1f75d4d5cb4e52e5c637336` | `git -C <scratch> write-tree` on the 1,697-entry reference index = `77c598…`; `ls-tree 77c598` root entries = **11**; `ls-tree -r 77c598` = **1697** |
| Import root tree (1,698 entries) | `cc447fd949567fa17d22c400c3fa7d1861d03e0c` | Rebuilt from the 11 root entries of `77c598` **plus** the `.gitattributes` entry (blob `12c5b038`) → `git mktree --missing` reproduces `cc447f` **exactly**; `ls-tree cc447f` root = **12**; `ls-tree -r cc447f` = **1698** |
| `.gitattributes` blob | `12c5b03852811ccea488a172f0164c4df1e087dc` | `git hash-object` (default **and** `--path=.gitattributes`) both = `12c5b038`; file is 823 B, **0 CR**, no BOM |
| Pre-import tree | `6ab167cced7d66753d015b0d7de046119a067db7` | mirror `rev-parse 754c054^{tree}` |
| Git empty tree | `4b825dc642cb6eb9a060e54bf8d69288fbee4904` | SHA-1 of `"tree 0\0"` |

**What each hash identifies (precisely):**
- `77c598…` = the root tree of the 1,697 imported **paths only** — i.e. the candidate content addressed by Git
  under the adopted attributes. It is *not* the eventual repo tree.
- `cc447f…` = the root tree of the imported repo **after** commit 2 = `77c598…` root entries + a root
  `.gitattributes` entry → **1,698** recursive entries, **12** root entries (11 candidate roots + `.gitattributes`).
  This is the value the tree guard asserts.
- The per-path **blob OIDs** (`AO04-MANIFEST-BLOB-IDS.tsv`, all mode `100644`) identify the LF-normalized text
  blobs / byte-exact binary blobs; they are the components of the two trees above.
- `6ab167cc…` identifies the website tree being replaced; it is the rollback target.

**Attributes ↔ blob manifest are consistent:** re-hashing all 1,697 files with the **exact** adopted policy
reproduces all 1,697 manifest blob IDs (see §5). The staging list is exactly the 1,697 manifest paths
(§6). No contradiction found between trees, attributes, manifest, and staging list.

---

## 4. Required review area 3 — All 1,697 path entries

Enumerated the candidate and reconciled it against all three artifacts:

| Check | Result |
|---|---|
| Candidate files / bytes | **1,697 / 22,943,423** |
| `MANIFEST-INCLUDE.tsv` rows | 1,697 · **unique 1,697** · duplicates **0** |
| in-manifest-not-on-disk | **0** |
| on-disk-not-in-manifest | **0** |
| per-file SIZE mismatches | **0** |
| per-file SHA-256 mismatches | **0** |
| `AO04-MANIFEST-BLOB-IDS.tsv` | 1,697 data rows · unique 1,697 · **all mode `100644`** |
| `AO04-STAGING-PATHSLIST.nul` | 1,697 entries · **trailing NUL present** · duplicates **0** · set == manifest set (both directions 0) |
| Blob-manifest set vs include-manifest set | symmetric difference **0** |
| Manifest kinds | `TRACKED` 1,344 + `UNTRAKED` 353 = 1,697 (matches the record) |

- **Non-ASCII names:** exactly **32**, all valid UTF-8, all matching `wtd/src/stdlib/*.sha`; all 32 files exist
  and are non-empty. No case-fold collisions or reserved-name issues were found among them.
- **Ignore-matched tracked files:** `git check-ignore --stdin` over the full manifest returns **exactly two**
  paths — `wtd/docs/compiler/decisions/TECHNICAL_DEBT.md` and `wtd/test_simple.sha`. The fixture `.gitignore`
  blob equals the candidate's root `.gitignore` (`291ebc4c…`). `-f` is genuinely required.
- **`.gitattributes` is not ignored** (check-ignore returns nothing), so `git add -- .gitattributes` is safe.
- **No unexpected paths:** candidate root has exactly the 11 entries seen in `cc447f`; candidate contains **no**
  `.git`, **no** `.gitattributes`, **no** root `README.md` (only `SH-AUDIT-PREP-01/README.md`), consistent with
  `COMMIT-SEQUENCE.md` §8.

---

## 5. Required review area 4 — Staging and script guards; wrong-repo / out-of-manifest routes

**Guard inventory (`COMMIT-SEQUENCE.md` §4):** pre-existing-scratch guard (`throw`), clone of the literal target,
wrong-repo guard (`origin` must equal target and must not be the forbidden remote), baseline guard
(`HEAD == 754c054` **and** `HEAD^{tree} == 6ab167cc`), pinned config (`core.autocrlf=false`,
`core.precomposeunicode=false`), review branch, `robocopy` exit-code guard (`>= 8` throws), private staging via
**pathspec-file** (not `git add -Af`), hard index-count guard (`git ls-files == 1698`), hard tree guard
(`git write-tree == cc447f`), push of **`import/compiler` only**.

**Routes to the wrong repository.** The only remote-operating commands are `git clone $target …` and
`git push -u origin import/compiler`; there is no `remote add`/`set-url`/`insteadOf` usage, and the local
`A:\wtd` `origin` (`GoldenCodeSaaf/wtd`) is never touched. The URL-string guard is effectively tautological
after `clone` (origin is set to the clone URL), but the **real** identity binding is the baseline guard: a wrong
repo would have to share `main == 754c054…` *and* tree `6ab167cc…` to pass. Even a transport-level
`url.<x>.insteadOf` rewrite cannot survive that check. **No route to the prohibited remote found.**

**Routes to stage outside the approved manifest.** Staging is `git add -- .gitattributes` followed by
`git add -f --pathspec-from-file=AO04-STAGING-PATHSLIST.nul --pathspec-file-nul`. There is no `-A`, no glob, and
no bare `git add`. Extra files cannot be staged; a *missing* or *substituted* path list is caught by the hard
count guard (1,698) and hard tree guard (`cc447f`). Both guards fail closed with `throw` **before** `git commit`.
**No out-of-manifest staging route found** (behaviour itself is an execution-time validation, correctly deferred).

**Identified gaps (minor):** `COMMIT-SEQUENCE.md:117` asserts only `user.email`, while R-12's disposition
mentions `user.name`/`user.email` (F-07). The AO04 blurb "removes reliance on `Copy-Item` (R-07)" is slightly
overstated: the dangerous `Copy-Item -Recurse` is indeed gone, but `.gitattributes` is still placed by a
single-file `Copy-Item` (`COMMIT-SEQUENCE.md:140`) — a benign, non-nesting copy.

---

## 6. Required review area 5 — `robocopy /E` design review (not executed)

`robocopy $cand . /E /NFL /NDL /NJH /NJS /NP` with `if ($LASTEXITCODE -ge 8) { throw }`.

Design assessment: `/E` copies subdirectories including empty ones and **merges** into an existing destination
without nesting — the correct replacement for the failed `Copy-Item -Recurse` concern (R-07). The exit-code
policy is correct: robocopy `0–7` = success (0 none copied, 1 copied, 2 extra dest files, 3 both, …); `>= 8`
indicates failure and aborts. Because the destination is a clone root after commit 1 (empty or near-empty),
merge-vs-nest ambiguity is removed. The subsequent `git add` is manifest-scoped, so even an unexpected
destination extra file cannot enter the index, and the count/tree guards are the backstop. **No design defect.**
Actual merge behaviour remains a **deferred runtime check** (correctly flagged by AO04).

---

## 7. Required review area 6 — Historical evidence preservation

| Artifact | Bytes | Recomputed SHA-256 | Status |
|---|---:|---|---|
| `build-candidate.log` | 438 | `41AAEE7BACCB0780A748FFE9E11D9216981566A223B819E5143C8656C385374C` | byte-identical, `SUPERSEDED` |
| `verify-candidate.log` | 788 | `010B4C23346AB26A7E3AA718093DF9B5AA84A2C7FFB4345D271FC04DD12DE916` | byte-identical, `SUPERSEDED` |
| `AO03-INCLUDE-GAPS.txt` | 118 | `FEBE0054C49D5620F9F8E730C022CCFAA3310F0B204B6ABDA882BC20929AED36` | byte-identical, `SUPERSEDED` |

All three match `AO04-SUPERSEDED-EVIDENCE-INDEX.md` and `AO04-ARTIFACT-HASHES.tsv` exactly; nothing was
truncated or overwritten. Supersession is recorded in the companion index (the "clear marking"), leaving the
bytes untouched — the accepted approach for non-destructive labeling.

**Addenda placement (one-status-line contract):**
- `AO-GITHUB-MIGRATION-03-COMPILER-COMPLETENESS-AUDIT.md` — addendum at L285–298, then the single status line at
  **L300** (`COMPILER CANDIDATE COMPLETE — READY FOR ARCHITECT REVIEW`). Inserted **before** the status line ✔
- `READINESS-PRECONDITIONS-AND-REVIEW.md` — addendum at L190–202, then the single status line at **L204**.
  Inserted **before** the status line ✔
- `PHASE-E-PREPARATION-REPORT.md` — its (older, AO-03) addendum sits **after** its status line (L109–110). That
  report is not one of the two "single-status-line" reports AO04 amended, so this is expected, not a defect.

---

## 8. Required review area 7 — R-01 … R-15 reconciliation

| ID | AO04 disposition | Independent reconciliation |
|---|---|---|
| R-01 HIGH | CORRECTED — union recipe removed; append-only rollback vs tree identities | ✔ `ROLLBACK.md` §0/§2 forbids `git checkout <tree> -- .`; Option A correct; **F-03** (Option B script bug) |
| R-02 HIGH | CORRECTED — 3-layer identity; blob IDs; pinned config | ✔ TRUE (1,697/1,697 reproduced). **F-01/F-02** (prose count 659≠655; classification rule omits lone-CR) |
| R-03 MED | CORRECTED — config pinned; count check hard `== 1698` | ✔ `COMMIT-SEQUENCE.md:124–125,146` |
| R-04 MED | CORRECTED — `--pathspec-from-file` + `--pathspec-file-nul`, `-f` | ✔ L142–143; deferred execution validation correctly noted |
| R-05 INFO | NO CHANGE — two ignore files handled, keep `-f` | ✔ check-ignore returns exactly the two |
| R-06 MED | CORRECTED — no root README; separate later commit | ✔ §8; candidate root confirmed README-less |
| R-07 MED | CORRECTED — `robocopy /E` + exit guard | ✔ L138–139; see §6 |
| R-08 MED | CORRECTED — stale logs superseded non-destructively | ✔ byte-identical + indexed |
| R-09 MED | CORRECTED — UTF-8 re-scan, 174 sites 0 gaps, original preserved | ✔ true for `wtd/**`; **F-04** (scope not stated; 172 non-`wtd` sites unresolved) |
| R-10 LOW/MED | MITIGATED — UTF-8 console, pathspec-file, Linux CI check | ✔ encoding pinned (L97–98); residual documented |
| R-11 LOW | CORRECTED — `git diff --stat 754c054..import/compiler` | ✔ `COMMIT-SEQUENCE.md:162` |
| R-12 LOW | CORRECTED — preconditions/guards | ✔ mostly; **F-07** (`user.name` not asserted) |
| R-13 INFO | OPEN (execution precondition) | ✔ gates still closed |
| R-14 INFO | NOTED — 98 absolute-path files, unchanged | ✔ evidence file `ABSOLUTE-PATHS-FOUND.txt` has 98 lines; **F-05** (pattern-dependent) |
| R-15 INFO | NO ACTION — "38 vs 32" already corrected | ✔ PHASE-E addendum states 32; **F-08** (implicit, not an explicit retraction) |

All fifteen findings have an explicit, traceable disposition against the current files.

---

## 9. Required review area 8 — Fact separation

### Verified facts (independently reproduced this session)
1. Candidate = **1,697 files / 22,943,423 bytes**; manifests reconcile with **0** diffs.
2. **All 1,697 blob OIDs** reproduced independently. Git's real `text=auto` rule (proved by synthetic probes) is:
   a file is treated as **binary** if it has a NUL in the first 8,000 bytes **or a lone CR**; else it is
   LF-normalized. Under the adopted policy + `core.autocrlf=false`, all 1,697 IDs reproduce.
3. Candidate tree `77c598…` (1,697; 11 roots); import root tree `cc447f…` (**1,698**; 12 roots) rebuilt exactly.
4. Pre-import tree `6ab167cc…` (30 files) and empty tree `4b825dc…` confirmed.
5. `.gitattributes` = 823 B / `B668B00D…` / blob `12c5b038…`; **effective rules identical** to the proof fixture.
6. Staging list = 1,697 NUL-separated paths, SHA-256 `EE5BAA80…3911`, no duplicates.
7. Exactly two ignored tracked paths; `.gitattributes` not ignored; commit-1 `git rm` covers all 30 site files.
8. Historical evidence byte-identical; 16/16 inventory hashes correct; addenda correctly placed.
9. Settings items 1–4 and 15 are substantiated: mirror origin = target URL; mirror `main = 754c054…`;
   `754c054^{tree} = 6ab167cc…`; local `A:\wtd` origin = `GoldenCodeSaaf/wtd` (prohibited); `gh` absent.
10. Drives: `A:` ≈ 71 GB free, `C:` ≈ 2.4 GB, `D:` ≈ 0.05 GB, **no `E:`**.

### Design claims (sound; not executed)
- Rollback Option A yields exactly `6ab167cc…` (logically sound, guarded by the mandatory tree check).
- `robocopy /E` merges without nesting (§6).
- Pathspec staging yields exactly 1,698 index entries (§5).

### Deferred runtime checks (correctly flagged by AO04)
- Actual pathspec-staging behaviour and resulting `git ls-files`/`git write-tree` (guarded).
- Actual `robocopy` merge behaviour and exit code (guarded).

### Unknown remote settings (no direct evidence; OPEN)
- Push rights, branch protection/rulesets, required checks/reviewers, Pages source, Actions permissions,
  visibility, collaborators, default-branch config, security features, webhooks/apps.

---

## 10. Finding register

| ID | Sev | Exact claim (location) | Verification result | Disposition |
|---|:--:|---|---|---|
| **F-01** | LOW | "the committed bytes differ from Layer A bytes for the **659 CRLF text files**" (`COMMIT-SEQUENCE.md:31`) | **False count.** Git normalizes exactly **655** files; **659** is the "NUL-only" (naïve) count. The 4 extra are lone-CR files whose committed blob **equals raw bytes**: `closure/evidence/M1-SG-EVIDENCE/M1-SG-SCOPE-AUDIT.txt`, `wtd/docs/compiler/e3-closure-investigation-round.md`, `wtd/docs/compiler/decisions/ARCHITECTURE_DECISIONS.md`, `wtd/docs/forensics/CORRUPTION_REPORT.md` | Correct prose `659 → 655`; add a note that these 4 lone-CR files are stored byte-exact. **Non-material** (no identity changes). |
| **F-02** | LOW | Classification rule = "a NUL byte in the first 8000 bytes ⇒ binary" (`AO04-PROPOSED.gitattributes:5–6`; `COMMIT-SEQUENCE.md:72`; report §2.1) | **Incomplete.** Probes prove git's `text=auto` also treats a file with a **lone CR** as binary (`AAAA\rBBBB\r\n` and `AAAA\r\nBBBB\rCCCC\r\n` → raw; pure CRLF → LF). This is the mechanism behind F-01. | Amend the rule description to "NUL **or lone CR**". **Non-material** (recorded blobs are correct). |
| **F-03** | LOW/MED | `ROLLBACK.md` §2 Option B is "correct, equivalent" | **Not runnable as written.** Lacks `git checkout -b rollback/restore-site`; commits onto `main`; `git push -u origin rollback/restore-site` pushes a non-existent local branch. Fail-safe (no remote mutation before failure). | Add branch creation (or equivalent) to Option B. Option A remains correct. **Non-material** to the preferred path. |
| **F-04** | LOW | "`include_*!` literals scanned = **174** … gaps = **0**" (`AO03-INCLUDE-GAPS-CORRECTED.txt:7`) | **Scoped.** Candidate has **346** `include_str!` sites (0 `include_bytes!`). `wtd/**` = **174 / 0 gaps** ✔; the other **172** are *unresolved* and outside `wtd/`: `wdd/tests/golden_programs.rs` (150; `wdd` has **no `Cargo.toml`**) and `SH-AUDIT-PREP-01/bundle/wtd/**` (22; audit copy). `wtd/tests/certification/goldens/*` exists (compiler tests resolve). | State the `wtd/**` scope explicitly; the 172 sit in a non-workspace test and an audit bundle (pre-existing, AO-03-accepted). **Non-material** to the compiler import. |
| **F-05** | INFO | "98 candidate files contain absolute `A:\`/`C:\` paths" (`AO04` §3 R-14, from `ABSOLUTE-PATHS-FOUND.txt`) | Evidence file has **98 lines**; stricter scans give **80** (`A:\`+`C:\`), **110** (any drive-letter), **155** (drive + slash). Pattern-dependent. | INFO; candidate frozen; already out of scope. Definitional variance only. |
| **F-06** | LOW | "This is the 'configuration-independent' property" (report §2.2 / `IDENTITY-RECORD.txt` §5) | **True**, but the proof fixture's `.gitattributes` is **854 B** (a comment variant), not the **823 B** deliverable. Effective rule lines are **identical** (verified), so identities are unaffected. | Note that a comment-variant fixture was used. **Non-material.** |
| **F-07** | LOW | R-12: "`user.name`/`user.email` configured"; "removes reliance on `Copy-Item`" (report §3 R-12 / `COMMIT-SEQUENCE.md:117,140`) | Script asserts only `user.email`; `.gitattributes` is still placed with a single-file `Copy-Item` (benign). | Tighten wording; add `user.name` assertion if desired. **Non-material.** |
| **F-08** | LOW | R-15: "'38 stdlib modules' … already corrected by the AO-03 addendum" | PHASE-E addendum states **32** `wtd/src/stdlib/*.sha` but does not explicitly retract "38"; correction is implicit. | Optionally add an explicit retraction line. Historical/INFO. |

**No finding invalidates an object identity, a tree, the staging set, or a guard.** F-01 and F-02 are prose/mechanism
inaccuracies in an otherwise correct evidence set; F-03 is a bug in a non-preferred secondary rollback option;
F-04 is a scope omission in a corrected evidence file; F-05/F-08 are INFO; F-06/F-07 are provenance/wording.

---

## 11. Verdict

The identities that govern the import are **independently reproduced and correct**: the 1,697 files/bytes, all
1,697 blob OIDs (under the exact adopted policy with `core.autocrlf=false`), the candidate tree `77c598…`, the
import root tree `cc447f…`, the pre-import tree `6ab167cc…`, the empty tree, the `.gitattributes` blob, and the
deterministic NUL staging list. The staging design is manifest-scoped with fail-closed count/tree guards and no
route to the prohibited remote. Historical evidence is preserved byte-identical with clearly recorded
supersession, the two accepted reports keep exactly one status line, and every R-01…R-15 has a disposition. The
defects found are **non-material** prose/scope/wording items plus one bug in a non-preferred secondary rollback
option; none changes an identity, the staging set, or a guard's outcome.

Execution remains correctly **blocked** by unresolved external preconditions (fresh frozen pre-execution backup;
push rights; branch protection/required checks; Pages source) and by execution-time validations of pathspec
staging and `robocopy` behaviour.

**Recommended pre-execution corrections (non-blocking for architectural acceptance):** apply F-01, F-02, F-03,
F-04, and the F-06/F-07 wording fixes; keep the import gate closed until the external preconditions clear.

`AO04 ARCHITECTURALLY ACCEPTED — EXECUTION STILL BLOCKED`
