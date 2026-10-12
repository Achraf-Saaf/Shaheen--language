# AO06 — Remote Preconditions & Execution Readiness

**Authority:** Architect · **Mode:** READ-ONLY · **Status:** AUTHORIZED
**Date:** 2026-10-10 · **Target:** `Shahin-Programming-Language/shahin-language` · **Prohibited remote:** `GoldenCodeSaaf/wtd`
**Import gate:** CLOSED · **This document authorizes nothing.**

> Scope: establish the evidence-backed status of every remaining migration precondition after AO05, and complete the
> blockers register. Nothing was imported, staged, copied, built, tested, committed, pushed, or merged. No candidate
> file, live worktree, backup, index, branch, tag, ref, or remote setting was changed. No credential or token was
> entered, requested, stored, or exposed; only the credential-helper *name* was read. Only this document was created.

---

## 1. Read-only remote access determination

The approved target is a **private** repository. Access was probed with the least-invasive read-only method only.

| # | Method (exact) | Exit | Result |
|---|---|:--:|---|
| A1 | `git ls-remote --heads --tags https://github.com/Shahin-Programming-Language/shahin-language.git` | `0` | `754c05479caa04502a05fa61f1dcc8a43e2cdcb2  refs/heads/main` (and nothing else) |
| A2 | `git ls-remote --symref <target> HEAD` | `0` | `ref: refs/heads/main  HEAD` · `754c054…  HEAD` |
| A3 | anonymous — `git -c credential.helper= -c core.askPass= ls-remote <target>` | `128` | `fatal: could not read Username for 'https://github.com': terminal prompts disabled` |
| A4 | unauthenticated REST — `GET https://api.github.com/repos/Shahin-Programming-Language/shahin-language` | HTTP `404` | not found (GitHub hides private repos from unauthenticated callers) |
| A5 | `git config --get credential.helper` (global/system) | `0` | `manager` — **name only recorded**, no secret read |

**Determination.**

- **Git read reachability: AVAILABLE.** A1/A2 succeed **only because** the machine's Git Credential Manager has a
  **cached credential** for `github.com`; A3 proves the repository is **not public** (anonymous read is refused).
  This also independently re-confirms the target tip `main = 754c05479caa04502a05fa61f1dcc8a43e2cdcb2` and the
  default branch name `main`.
- **Administrative / settings access: NOT AVAILABLE.** No `gh` CLI (item 15), no API authentication, REST → 404.
  Branch protection, required checks, Pages, Actions, visibility, collaborators, webhooks, and security features
  cannot be read from this environment.
- **Push rights: NOT DETERMINED.** Read access through a cached credential says nothing about write permission, and
  the *identity* behind the cached credential was deliberately not inspected. A write probe (`git push --dry-run`)
  was **not** run — the authorization permits only `git ls-remote`.
- **Boundary respected.** A read-only `git ls-remote` is the only remote operation used. No credential was entered,
  requested, stored, or exposed; no credential helper or auth configuration was modified; no tool was installed.

---

## 2. Remote settings register (items 1–15)

Status follows the AO04 rule: **VERIFIED** only with direct evidence; otherwise **OPEN / UNKNOWN**.

| # | Item | Status | Evidence (this session, unless noted) |
|---|---|:--:|---|
| 1 | Push target URL | **VERIFIED** | mirror `inspection\shahin-language.git` `origin` = `https://github.com/Shahin-Programming-Language/shahin-language.git`; A1/A2 reach the same URL |
| 2 | Prohibited origin distinct & unused | **VERIFIED** | local `A:\wtd` `origin` = `https://github.com/GoldenCodeSaaf/wtd.git`; never touched |
| 3 | Target default branch & tip | **VERIFIED** | A1 = `main`; A2 symref = `refs/heads/main`; tip `754c05479caa04502a05fa61f1dcc8a43e2cdcb2` |
| 4 | Pre-import tree identity | **VERIFIED** | mirror `rev-parse 754c054^{tree}` = `6ab167cced7d66753d015b0d7de046119a067db7` |
| 5 | Push rights on the target | **OPEN / UNKNOWN** | read-only; write probe not authorized (A-note §1) |
| 6 | Branch protection / rulesets on `main` | **OPEN / UNKNOWN** | no admin access |
| 7 | Required status checks / reviewers | **OPEN / UNKNOWN** | no admin access |
| 8 | GitHub Pages source | **OPEN / UNKNOWN** | deploy mechanism corroborated: tree `754c054` contains `.github/workflows/deploy.yml` (Actions-based Astro deploy); actual Pages config not readable |
| 9 | Actions enabled + workflow permissions | **OPEN / UNKNOWN** | no admin access |
| 10 | Repository visibility | **VERIFIED (private)** | A3 anonymous read refused **and** A4 REST 404 ⇒ not public |
| 11 | Collaborators / team permissions | **OPEN / UNKNOWN** | no admin access |
| 12 | Default branch name | **VERIFIED (`main`)** | A2 `ref: refs/heads/main HEAD` |
| 13 | Secret scanning / Dependabot / Advanced Security | **OPEN / UNKNOWN** | no admin access |
| 14 | Webhooks / GitHub Apps / deploy keys | **OPEN / UNKNOWN** | no admin access |
| 15 | `gh` CLI availability | **VERIFIED (absent)** | `Get-Command gh` → not found |

**Change vs. AO04 second edition:** items **1, 3, 12** now carry *direct* `git ls-remote` evidence (previously
inferred), and item **10** is elevated from *inferred private* to **VERIFIED private**. No item moved the other way.

---

## 3. Execution preconditions

| Precondition | State | Evidence |
|---|:--:|---|
| Candidate frozen & unmodified | **VERIFIED** | `prepare\import-candidate` = **1,697 files / 22,943,423 B** (re-measured) |
| **Fresh frozen backup** immediately before execution | **PENDING** | existing `backup-2026-10-10_181034` captured source `HEAD milestone/i9.3 = 7642a685…` (== current live HEAD), but the **working tree keeps changing** (54 tracked-dirty / 165 untracked now; KPI files are regenerated by an active background process). A new frozen snapshot is required at execution time |
| Independent second device backup | **NONE** | single-drive risk accepted by the architect for **preparation only** — not a DR guarantee |
| `$scratch` free of collisions | **VERIFIED** | `A:\shahin-migration-20261010\execute\import-repo` does **not** exist (`Test-Path` → `False`), so the clone guard in `COMMIT-SEQUENCE.md` §4 can start clean |
| Baseline unchanged | **VERIFIED** | target tip still `754c054…`; its tree still `6ab167cc…` |
| Drive space | **NOTED** | `A:` 70.98 GB free · `C:` 2.72 GB free · `D:` 0.05 GB free · **no `E:`** |

**Live `A:\wtd` snapshot (read-only, `GIT_OPTIONAL_LOCKS=0`, no index write):**
`HEAD = 7642a685245effb5ac69594dc9ac4ac165b52bfe`, branch `milestone/i9.3`, **19 refs** (heads+tags+stash),
**2 stashes**, 54 tracked-dirty, 165 untracked. All of this must be preserved; none of it is imported.

**Existing backup integrity (from the accepted AO04 re-verification):**
outer bundle `shahin-outer-all-refs.bundle` SHA-256 `E7F72BC284684EBFEE9005696063AB36E0F71D4A14E381B892E957836169BDFD`;
site bundle `shahin-site-all-refs.bundle` SHA-256 `3B059022F428F4C2CA1BFE9BF370D9276E9E3A4CDA657C3761121798EC8986A1`;
both `git bundle verify` → "records a complete history … is okay". Site bundle restore test reproduced `754c054…`.

---

## 4. Deferred execution-time validations (design sound; must be proven at run time)

These are **not** unresolved design defects; they are behaviours that can only be confirmed when the sequence is
actually executed, and each is protected by a fail-closed guard:

| # | Behaviour | Guard |
|---|---|---|
| 1 | Pathspec staging yields exactly 1,698 index entries | `git ls-files` count `throw` |
| 2 | Resulting tree equals `cc447f…` | `git write-tree` `throw` |
| 3 | `robocopy /E` merges without nesting; exit `< 8` | `$LASTEXITCODE -ge 8` `throw` |
| 4 | 32 non-ASCII `wtd/src/stdlib/*.sha` names survive the round-trip | pathspec-file (NUL) + UTF-8 console; post-clone Linux CI check |
| 5 | `.gitattributes` placed by single-file `Copy-Item` (F-07 remainder) | tree guard + post-push blob check |

---

## 5. Pending plan/evidence corrections (directed by the architect; **not applied here**)

AO06 is READ-ONLY, so the architect-directed F-01…F-08 corrections are **recorded, not executed**. They touch plan
and evidence documents only and do **not** authorize any candidate change.

| ID | Target file | Required change | Type |
|---|---|---|---|
| F-01 | `COMMIT-SEQUENCE.md` (Layer-B note) | `659` → **`655`** CRLF-normalized files; note the 4 lone-CR files are stored byte-exact | prose |
| F-02 | `AO04-PROPOSED.gitattributes` comment, `COMMIT-SEQUENCE.md` §2, report §2.1 | classification rule = "NUL **or lone CR**" | prose/mechanism |
| F-03 | `ROLLBACK.md` §2 | exclude Option B (not runnable as written) or add the missing `git checkout -b` | plan correctness |
| F-04 | `AO03-INCLUDE-GAPS-CORRECTED.txt` | scope the "174 / 0 gaps" claim explicitly to `wtd/**` | scope |
| F-05 | `AO04` §3 R-14 | record that "98" is pattern-dependent, not an independent fact | INFO |
| F-06 | `AO04-IDENTITY-RECORD.txt` §5 / report §2.2 | note the proof fixture `.gitattributes` was 854 B with **identical effective rules**; do not call the two files byte-identical | provenance |
| F-07 | `COMMIT-SEQUENCE.md` §4 | assert `user.name` (not only `user.email`); document/replace the residual single-file `Copy-Item` | guard/wording |
| F-08 | `AO04` R-15 note / PHASE-E addendum | state the "38 → 32" retraction explicitly | INFO |

---

## 6. Consolidated blocker register (must close before any execution)

| # | Blocker | Evidence source | Owner action | Closes when |
|---|---|---|---|---|
| 1 | Push rights unknown | §1 (read-only) | owner confirms permission (UI) or authorizes a `--dry-run` write probe | write confirmed |
| 2 | Branch protection / rulesets | §2 #6 | Settings → Branches / `gh api …/branches/main/protection` | state read & compatible |
| 3 | Required checks / reviewers | §2 #7 | Settings → Branches (UI) | none block the review branch |
| 4 | GitHub Pages source & effect of removing `deploy.yml` | §2 #8 | Settings → Pages (UI) / `gh api …/pages` | source known; disable/re-point decided |
| 5 | Fresh frozen pre-execution backup | §3 | take + verify a new snapshot immediately before execution | snapshot hash-verified |
| 6 | Apply F-01…F-08 plan corrections | §5 | separate explicit authorization | corrections applied |
| 7 | Execution-time validations | §4 | run under the fail-closed guards | guards pass |
| 8 | Actions permissions / visibility / collaborators / security / webhooks | §2 #9,11,13,14 | Settings (UI) | informational; confirm no interference |

Items **1–4** are outside Git and outside rollback (`ROLLBACK.md` §3). Items **6–7** are plan/execution hygiene. None
of these is satisfied by AO06; AO06 only makes their state explicit and evidence-bearing.

---

## 7. Read-only actions available to the owner to close OPEN items

All are read-only and require the owner's own credentials (not available to this agent):

```text
# push rights (least-invasive write probe — OWNER authorized; not run by AO06)
git push --dry-run https://github.com/Shahin-Programming-Language/shahin-language.git HEAD:refs/heads/ao06-probe

# settings (requires gh or a token)
gh api repos/Shahin-Programming-Language/shahin-language/branches/main/protection
gh api repos/Shahin-Programming-Language/shahin-language/pages
gh repo view Shahin-Programming-Language/shahin-language --json visibility,defaultBranchRef
```
UI equivalents: **Settings → Branches**, **Settings → Pages**, **Settings → Actions → General**,
**Settings → Collaborators**, **Settings → Code security**, **Settings → Webhooks/Integrations**.

---

## 8. What was NOT done

No import, staging, copy, build, test, commit, push, merge, branch/tag/ref creation or deletion, and no remote or
target-repo mutation. No candidate file, live worktree, backup, index, or GitHub setting was changed. No credential
or token was entered, requested, stored, or exposed, and no credential helper or auth configuration was modified. The
F-01…F-08 corrections were **not** applied. Only this document was created.

---

## 9. Status

`AO06 READ-ONLY ASSESSMENT COMPLETE — IMPORT GATE REMAINS CLOSED`
