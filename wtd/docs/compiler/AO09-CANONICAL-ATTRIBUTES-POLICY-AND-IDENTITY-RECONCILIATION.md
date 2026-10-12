# AO09 — Canonical Attributes Policy & Identity Reconciliation

**Authority:** Architect / Project Lead
**Date:** 2026-10-10
**Mode:** Local contract correction, blob/tree identity recalculation, isolated no-remote verification
**Remote mutation:** PROHIBITED · **Import gate:** CLOSED
**Toolchain observed:** git 2.49.0.windows.1 (as pinned by the plan: `core.autocrlf=false`, `core.precomposeunicode=false`)

## Summary

F-02 is **resolved in the canonical file**. The comment in `AO04-PROPOSED.gitattributes` was corrected to state the
real classification rule (binary on **a NUL byte anywhere** OR **a lone CR**), which **necessarily changes** the
`.gitattributes` blob and therefore the planned import root tree. Every dependent guard, identity record, manifest
reference, and rollback/execution-plan reference was re-baselined to the new identities; the AO04 identities are
preserved as historical records. No candidate file, candidate blob, or candidate tree changed. Verified by an
isolated, no-remote replay plus an independent `git mktree` cross-check. The import gate remains **CLOSED**.

---

## 1. Evidence that pinpoints the accurate rule (OBSERVED — isolated staging probes)

All probes ran in fresh temp repos under `%TEMP%\opencode\ao09-*` with `.gitattributes` = `* text=auto eol=lf`,
`core.autocrlf=false`. Ground truth = the **indexed blob** (`git ls-files -s`) compared against the locally computed
raw blob SHA-1.

| Probe file | Content (bytes after 8 KB) | Indexed blob | Verdict |
|---|---|---|---|
| `crlf.txt` | `x␍␊y␍␊` | LF form | text → **converted to LF** |
| `lone.txt` | `x␍y␍` (lone CR only) | raw | **byte-exact (binary)** |
| `mixed.txt` | CRLF + lone CR | raw | **byte-exact (binary)** — one lone CR wins over thousands of CRLFs |
| `big_lone.txt` | 9,000 `a` + ␍ + `b` | raw | lone CR **past byte 8000** still binary |
| `crlf_nul_early.txt` | CRLF + NUL at byte 4 | raw | NUL ⇒ binary |
| `crlf_nul_late.txt` | CRLF + NUL at byte ≈ 9,007 | raw | NUL **past byte 8000** still binary |
| `verylate_nul.txt` | CRLF + NUL at byte ≈ 200,005 | raw | **no 8000-byte window** — NUL anywhere is binary |
| `verylate_cr.txt` | CRLF + lone CR at byte ≈ 200,005 | raw | lone CR anywhere is binary |

**Observed rule (git 2.49.0.windows.1):** a file is **binary/raw** if it contains **a NUL byte anywhere** **or** a
**lone CR** (a CR not immediately followed by LF) anywhere; otherwise it is text and is stored LF.

**Consequence:** the AO04-era comment phrase *"a NUL byte appears in its first 8000 bytes"* is **inaccurate** in the
pinned toolchain and was dropped, in addition to the F-02 lone-CR omission. Both are comment-only corrections; the
**11 effective attribute rules are unchanged** (identical rule set, verified below).

---

## 2. Original vs corrected canonical file (content, verbatim)

### 2.1 Original — AO04 canonical (now historical record)

`AO04-PROPOSED.gitattributes` — **823 bytes**, LF-only, no BOM, SHA-256
`B668B00D9C678E13B6AFD6E933749530EFABB63948942DB8A9C2671ECAA6F97A`, blob `12c5b03852811ccea488a172f0164c4df1e087dc`:

```gitattributes
# Shahin compiler repository - explicit line-ending & binary policy (AO04).
# Goal: deterministic, host-independent Git object identity (no reliance on core.autocrlf).
#
# Layer 1 - content classification:
#   `text=auto` treats a file as binary if a NUL byte appears in its first 8000 bytes;
#   every other file is text and is normalized to LF in the repository and checked
#   out with LF on every platform.
# Layer 2 - explicit, byte-exact overrides for the binary types present in this tree.
#
# Note: the capstone *.bin fixtures contain no NUL byte and are intentionally left to
#       `text=auto` (LF-normalized), which matches the reference Git objects.
* text=auto eol=lf

*.dll  binary
*.exe  binary
*.obj  binary
*.o    binary
*.a    binary
*.lib  binary
*.pdb  binary
*.png  binary
*.ico  binary
*.icns binary
```

### 2.2 Corrected — AO09 canonical

`AO04-PROPOSED.gitattributes` — **855 bytes**, LF-only, no BOM, SHA-256
`733EBD26D5BA750325BE88975A6724100A9A5343E10394C8541B9F19E61E69F6`, blob `6726ce6aaccda6103b1898546f2d368822ef2358`:

```gitattributes
# Shahin compiler repository - explicit line-ending & binary policy (AO04).
# Goal: deterministic, host-independent Git object identity (no reliance on core.autocrlf).
#
# Layer 1 - content classification:
#   `text=auto` treats a file as binary if it contains a NUL byte, or a lone CR
#   (a CR not immediately followed by LF); every other file is text and is
#   normalized to LF in the repository and checked out with LF on every platform.
# Layer 2 - explicit, byte-exact overrides for the binary types present in this tree.
#
# Note: the capstone *.bin fixtures contain no NUL byte and are intentionally left to
#       `text=auto` (LF-normalized), which matches the reference Git objects.
* text=auto eol=lf

*.dll  binary
*.exe  binary
*.obj  binary
*.o    binary
*.a    binary
*.lib  binary
*.pdb  binary
*.png  binary
*.ico  binary
*.icns binary
```

Only the Layer-1 comment block (lines 4–7) differs. Effective rules identical (11/11, verified by extraction in
§5). The 4 lone-CR files remain byte-exact under both versions; the rule was already enforced by Git's classifier —
only the documentation comment was wrong.

---

## 3. Identity before → after (RECALCULATED)

| Identity | AO04 (historical) | AO09 (canonical) | Unchanged? |
|---|---|---|---|
| `.gitattributes` file size | 823 B | **855 B** | changed (needed) |
| `.gitattributes` SHA-256 | `B668B00D9C…CAA6F97A` | **`733EBD26D5…E61E69F6`** | changed |
| `.gitattributes` blob ID | `12c5b03852811ccea488a172f0164c4df1e087dc` | **`6726ce6aaccda6103b1898546f2d368822ef2358`** | changed |
| Candidate tree (1697 paths) | `77c59817db0c796ab1f75d4d5cb4e52e5c637336` | `77c59817db0c796ab1f75d4d5cb4e52e5c637336` | **unchanged** |
| **Import root tree (1698)** | `cc447fd949567fa17d22c400c3fa7d1861d03e0c` | **`95895a635ef407189268078d824439fc82e1dc33`** | changed |
| Pre-import tree (`754c054`) | `6ab167cced7d66753d015b0d7de046119a067db7` | `6ab167cced7d66753d015b0d7de046119a067db7` | unchanged |
| Empty tree | `4b825dc642cb6eb9a060e54bf8d69288fbee4904` | `4b825dc642cb6eb9a060e54bf8d69288fbee4904` | unchanged |
| 1,697 candidate per-path blob IDs | as authored | identical | **unchanged** |

**Why the tree must change:** the import root tree contains the `.gitattributes` blob. The corrected comment changes
that blob (`12c5b038…` → `6726ce6a…`), so the root tree necessarily changes (`cc447f…` → `95895a63…`). Keeping the
old planned tree would require keeping the inaccurate comment — the exact conflict F-02 flagged. The 1697 candidate
blobs and the candidate tree do not depend on `.gitattributes` (path-only tree) and are untouched.

**New import tree = candidate tree 77c598… + exactly one root entry** `100644 blob 6726ce6a…	.gitattributes`
(sorted first). Verified structurally: the 11 other root entries are byte-identical to `77c598…`.

---

## 4. Verification evidence (OBSERVED — isolated, no-remote)

### 4.1 Isolated replay

Scratch: `%TEMP%\opencode\ao09-dryrun-20261010-232415` (fresh, disposable; **0 remotes**; no fetch/push/clone of
any remote; no branch created; nothing committed).

| Check | Expected | Result |
|---|---|---|
| `git remote` | empty | `[]` ✅ |
| `robocopy /E` of frozen candidate into scratch | exit < 8 | exit **3** (copied + extras; < 8 = success) ✅ |
| pinned config | `core.autocrlf=false`, `core.precomposeunicode=false` | set ✅ |
| `git add -- .gitattributes` then `git add -f --pathspec-from-file=… --pathspec-file-nul` | 1,698 paths | `git ls-files` = **1698** ✅ |
| `git write-tree` | **`95895a63…`** | ✅ (root entries 12; recursive 1698) |
| index `.gitattributes` blob | `6726ce6a…` | ✅ |
| candidate-only tree (`write-tree` after `rm --cached .gitattributes`) | `77c598…` | ✅ unchanged |
| set equality vs authoritative manifest `AO04-MANIFEST-BLOB-IDS.tsv` | 1,697/1,697 | **0 missing / 0 extras** ✅ |
| non-ASCII paths preserved | 32 | **32** ✅ |
| force-add set (`-ci --exclude-standard`) | exactly 2 | **2** ✅ |

> **Note (verification hardening):** between sessions a temporary-directory cleaner pruned the empty `refs/`
> directories of the AO08/AO09 scratch repos, which made git reject them until the empty `refs/heads` and
> `refs/tags` directories were recreated (non-destructive; no object/index/HEAD change). After the repair the
> AO09 scratch was re-read end-to-end and every value above was reconfirmed: `git ls-files` = 1698, index blob
> `6726ce6a…`, `write-tree` = `95895a63…` (12 root / 1698 recursive entries), 0 remotes, 0 commits, and
> `new-tree − .gitattributes == candidate tree 77c598…`.

### 4.2 Independent cross-check (`git mktree`)

`git ls-tree 95895a63… -- .gitattributes` (1 line) + `git ls-tree 77c598…` (11 lines) → `git mktree` →
**`95895a635ef407189268078d824439fc82e1dc33`** ✅ (matches the replay tree exactly).

Structural comparison: `ls-tree 95895a63…` minus the `.gitattributes` entry == `ls-tree 77c598…` exactly
(11/11 identical entries) ✅.

### 4.3 Candidate re-confirmation (OBSERVED)

`import-candidate` = **1,697 files / 22,943,423 bytes** (recounted); `AO04-MANIFEST-BLOB-IDS.tsv` SHA-256 =
`6E1D3EFE4CB76E3091C626FEBF065FEDD4842EACB9A58501DF59B4AE8C97BC03` (unchanged). The candidate itself was not
touched; no file inside it was staged, re-hashed, or rewritten by AO09.

---

## 5. Dependency impact — every affected artifact (and disposition)

### 5.1 Re-baselined (live plan/identity documents; old values preserved as historical)

| Artifact | What changed | New SHA-256 |
|---|---|---|
| `prepare\AO04-PROPOSED.gitattributes` | Layer-1 comment corrected (F-02 resolved; "first 8000 bytes" removed as inaccurate) | `733EBD26D5BA…E61E69F6` |
| `prepare\COMMIT-SEQUENCE.md` | header identities (L8–9); AO09 note; §0 tree row + C-note; §2 rule text (NUL anywhere + lone CR; F-02 RESOLVED); script `$EXPECTED_IMPORT_TREE`; blob-guard comment + value; §4.1 intro scratch path + guards **G4/G9/G11/G18**; §5 post-push tree + SHA-256 | `D09B8E7404659D37F8E59238A6B09B1D92D5F0E9E20C3AECFC39B0B8CE08AE4A` |
| `prepare\AO04-IDENTITY-RECORD.txt` | AO09 revision header; §2 size/SHA-256/blob; F-02 note; §3 import tree + method note; §5 F-06 note; §7 tree identity; §8 hash rows (AO09 + AO04 historical) | `F0E6CB7E28C44518ACE0ECC9467175DA5CADC838F37548BFD3BEB4D6C0FD1771` |
| `prepare\AO04-MIGRATION-PLAN-EVIDENCE-REMEDIATION.md` | AO09 note; §2.1 identity line + byte-content line + F-02 bullet (RESOLVED); §2.2 import-tree row + F-06 note + corrected-claim; §2.3 write-tree guard | `73828244B05B198A637093D9596EBF8355B785BA5AC636C3D3B9824CF2526714` |
| `prepare\ROLLBACK.md` | AO09 note (post-import row); rollback target `6ab167cc…` and append-only model unchanged | `C72C90EBB1D0E64270FD9858763D2D45687D715857F3152092E26B1A57698F43` |

Guards affected (all fail-closed values now canonical-AO09): **G9** (import tree `95895a63…`), **G11**
(`.gitattributes` 855 B / 0 CR / no BOM / blob `6726ce6a…`), **G4** (report: 1,697/1,697 → tree `95895a63…`),
**G18** (`77c598…` ≠ `95895a63…`). Guards **G7** (baseline `754c054…`/`6ab167cc…`), **G8** (empty tree
`4b825dc…`), **G10** (candidate tree `77c598…`) are identity-independent of the comment and **unchanged**.

### 5.2 Preserved historical (intentionally NOT modified; still carry the AO04 values)

| Artifact | Why unmodified |
|---|---|
| `prepare\AO04-ARTIFACT-HASHES.tsv` | AO04 immutable hash inventory; still lists 823 B / `B668B00D…` for `AO04-PROPOSED.gitattributes` — this is the historical snapshot |
| `prepare\AO04-SUPERSEDED-EVIDENCE-INDEX.md` | AO04 historical index; its L17 `cc447f…` is superseded by this report |
| `prepare\AO-GITHUB-MIGRATION-03-COMPILER-COMPLETENESS-AUDIT.md` (L298) | accepted AO-03 historical audit |
| `wtd\docs\compiler\AO05-…ARCHITECT-REVIEW.md`, `AO06-…READINESS.md`, `AO08-…DRY-RUN…md` | frozen historical evidence (AO08's "not edited / identity conflict" narrative is superseded by AO09 by design) |
| `prepare\PHASE-E-PREPARATION-REPORT.md`, `AO03-*` evidence, backups, stashes, refs | untouched, byte-identical |

### 5.3 Unaffected (verified unchanged)

`AO04-MANIFEST-BLOB-IDS.tsv` (candidate-only; does not include `.gitattributes`), `AO04-STAGING-PATHSLIST.nul`
(SHA `EE5BAA80…69B3911`), `MANIFEST-INCLUDE.tsv` / `MANIFEST-EXCLUDE.tsv`, the frozen candidate, the target mirror
(`main` `754c054…`), the live `A:\wtd` repo, and all remotes/settings.

---

## 6. Zero-mutation confirmation (protected state)

- **Candidate:** untouched — 1,697 files / 22,943,423 bytes; manifest SHA-256 unchanged; candidate tree
  `77c598…` reproduced byte-identically.
- **Live repo `A:\wtd`:** no git command was executed against it (read-only for this phase); no index/staging/commit
  anywhere; no force-push, no history rewrite; rollback model remains append-only.
- **Target clone / mirror / backups / refs / stashes / remotes:** untouched.
- **GitHub settings / credentials / tools / `gh`:** no changes (no admin access; nothing attempted).
- **Only mutation:** the five plan documents in §5.1 (local, `A:\shahin-migration-20261010\prepare\` and the new
  report), all dated/corrected append-only with AO04 values preserved inline and in §5.2. Historical hashes in
  `AO04-ARTIFACT-HASHES.tsv`, AO05, AO06, AO08 are intact.
- **Scratch:** the AO09 replay directory is retained (like AO08's) for evidence; it is disposable and remote-less.
  (If a future verifier sees git reject the scratch as "not a git repository", recreate the empty `refs/heads` +
  `refs/tags` dirs — the temp cleaner prunes empty dirs; no data is lost, see §4.1 note.)

## 7. Still merely DOCUMENTED (not exercised at execution; unchanged by AO09)

The following must be re-validated at execution time and are **not** claimed as passed by this report: full
`robocopy /E` merge into a clone that still contains the site (G17); live `HEAD`/baseline re-check (G7); non-ASCII
round-trip on the actual push host (G14 residual); and the execution-time staging guards G3/G5/G6/G15.

## 8. Status

**F-02 resolved in the canonical file and the supporting plan; all dependent identities agree (blob `6726ce6a…`,
import tree `95895a63…`); historical evidence preserved; candidate untouched (1,697 / 22,943,423 B); zero mutation
of protected state; import gate remains CLOSED.**
