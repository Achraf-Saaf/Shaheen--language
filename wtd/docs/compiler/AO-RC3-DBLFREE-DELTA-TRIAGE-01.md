# AO-RC3 DBLFREE Delta Triage 01

Date: 2026-10-29
Status: **read-only triage; root cause unresolved**
Scope: compare the retained RC-3 evidence snapshots for
`compiler/combined.sha` in `target/d1-evidence`.

Current-state note (2026-10-30): this report is historical and does not describe
the current gate. The refreshed `compiler/combined.sha` run is Accept with
OGA-DROP 311 sites and OGA-DBLFREE 363 sites, both with zero violations; the
21-file compiler corpus also had no DROP/DBLFREE failures among its 8 files
that reached the gate. These fresh results supersede the old violation counts
for current status, while the source-level attribution questions documented
below remain unresolved as historical causality questions.

## Evidence inspected

Compared `combined_pre.txt` with `combined_v2.txt`. These are retained logs,
not a fresh rebuild, so this report makes no claim about the current working
tree or a runtime execution.

| Snapshot | DBLFREE total in gate summary | R1 diagnostics | R2 diagnostics | R3 diagnostics |
|---|---:|---:|---:|---:|
| `combined_pre.txt` | 76 | 0 | 0 | 76 |
| `combined_v2.txt` | 81 | 2 | 3 | 76 |

The five-count increase in these logs consists of **two R1** diagnostics and
**three R2** diagnostics. R3 remains at 76. Thus the retained pair does not
support attributing the change to additional never-initialized destruction;
the newly surfaced cases concern repeated destruction and destruction of
moved-out projections.

The snapshots repeat the same diagnostic lines across gate reporting sections.
The counts above are occurrences in the `GATE-DIAG` stream, not counts of
distinct MIR sites. The log excerpt identifies the added projection sites as
locals 25, 31, and 37, with fields 1 and 2 involved. It does not identify the
source fixture or provide enough MIR context to decide whether each is a real
ownership violation or a counter-evidence exposed by RC-3's call-edge state.

## Git history

The checked-out branch is `milestone/i9.3` at `df1efa2` (2026-10-13). RC-3's
implementation is present in the working tree as uncommitted changes; it is
not present at that branch tip. The repository also contains disconnected
checkpoint snapshots `2417925` (2026-10-21) and `1a8e875` (2026-10-27), both of
which already contain the normal-return call-destination logic and its focused
tests. Those snapshots show RC-3 existed by 2026-10-21, but they do not provide
a parent-linked commit introducing it. Therefore Git cannot establish the
specific introducing change, the exact time the diagnostic delta appeared, or
whether that delta came from RC-3 versus another working-tree change.

This means the two retained diagnostic logs are not a sufficient before/after
causal comparison: the pre-snapshot may not be the immediate parent of the
RC-3 implementation. The full source tree also has many unrelated local
changes, so a clean attribution needs a recorded RC-3-only build or a controlled
comparison against a checkpoint with just the call-edge change varied.

## Disposition

**2026-10-30 current-tree update:** the historical snapshot comparison above
remains useful only for causal attribution of the old RC-3 delta. It is no
longer the current gate state. After fixing terminator-boundary movement in
NLL's statement remap and preventing repeated block renumbering from rebinding
records from deleted blocks, a fresh build reports `compiler/combined.sha` as
**Accept**: OGA-UAM and OGA-MOVE have zero false moves, OGA-DROP verifies 291
sites with zero gaps/violations, and OGA-DBLFREE verifies 376 sites with zero
gaps/violations. `compiler/diagnostic.sha` also reports **Accept** with 24
destruction sites and zero DBLFREE gaps/violations; its subsequent runtime
compilation is blocked by the host's `A:\Temp` write permission. The current
tree's targeted and library tests are recorded in the ownership program log.
The old “local 14 remains” disposition below describes only the retained
historical logs and must not be used as the current verdict.

1. Do not suppress or relabel these R1/R2 findings based on this comparison.
2. Before changing code, map each diagnostic to its fixture, function, MIR
   block/site, and the corresponding initialization, move, and drop events.
3. Re-run the exact corpus comparison from recorded binaries and preserve
   unique-site counts separately from repeated log occurrences.
4. Keep RC-3 corpus closure **OPEN** until the R1/R2 sites and the remaining
   `local 14` missing-drop report have independent explanations and targeted
   regression evidence. The retained logs alone do not establish runtime
   safety.

## Source artifacts

- `target/d1-evidence/combined_pre.txt`
- `target/d1-evidence/combined_v2.txt`
- `docs/compiler/AO-CORPUS-REJECT-25-REMEDIATION-CONTRACT-01.md`, section 5.4
- `docs/compiler/AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md`, RC-3 row
