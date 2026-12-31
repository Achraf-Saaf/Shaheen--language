# M1-SG — Revision 3 Summary (per review)

This is a delta-only summary. The full text is `M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md` (Revision 3).

## Decisions incorporated

| Decision | Location | Action |
|---|---|---|
| X1 withdrawn — final | §1.1 (Rule X2), §7 | Removed "pending Rule X1", marked `Withdrawn — final`. |
| X2-c selected, X2-a/X2-b rejected | §1.1, §1.3 (Rules X4–X4.4), Rule X5 | Added explicit rejection table, invariants, and 3 separate checks (CLI manifest validation, Library witness verification, ArenaPolicy equivalence). |
| CLI↔library cross-layer claim retired | §5.1, §7, §9 | `AC-7` replaced by **ArenaPolicy equivalence** under controlled library invocations. Phrase `cross-layer reproducibility` retired (Rule X5). |
| B1–B5 unified, B5 behavioural | §6, §6.1, Rule B-R1 | Renamed N1–N5→B1–B5. B5 rewritten to require the **same public production verification entry point** and to forbid helper-only testing. Bidirectional binding added. |
| Finding 6 rejection retained | §1.2 (Rule X3.1), §7 | Rejection stays visible; may not be counted `Accepted` or removed. `Non-reproducible` removed from evidence-disposition axis. |
| Three-axis clean separation | §3.3, §1.3 | Evidence disposition narrowed to Attributable/Unattributable/Non-substantive. ArenaPolicy equivalence never folded into attribution/tallies. |

## Net result unchanged (honest figure)

`10 of 118` (8.5%): pipeline-`Accepted`, fully `Attributable`, four-way distinct. ArenaPolicy equivalence is a **separate, not-yet-measured** figure and must not be folded in (Rule X4.2).

## State

**AMENDMENT REQUIRED · IMPLEMENTATION PAUSED · X1 final · X2-c approved · B5 approved · Finding 6 retained.**

No cargo, no compile, no test run, no source changes, no golden changes, no commits. HEAD `7d0ac19`, tree `85ea4dc2`, 0 commits. Semantic surface unchanged (0-line diff).