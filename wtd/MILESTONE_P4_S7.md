# MILESTONE — P4/S7: M5 quality, performance, and robustness gates (part 1)

**Date:** 2026-12-30 · **Status:** closed by measurement (slice scope)
**Prereg:** `docs/compiler/AO-P4-S7-M5-QUALITY-PREREG-01.md`
(SHA-256 `088FC6BE…40B90`)
**Results:** `docs/compiler/RESULTS_P4_S7_M5_QUALITY.md`

## Delivered

| M5 gate | Mechanism | Result |
|---|---|---|
| Determinism (100 runs) | `tests/p4_s7_m5_quality_gates.rs` corpus ×100 | identical order+codes+ranges+messages |
| Robustness corpus | same file, 8 edge inputs | no panic; all ranges in UTF-16 bounds — **caught and fixed a real OOB range defect** (`src/lsp/lint.rs` clamp) |
| Diagnostics p95 ≤150 ms | timed `lint::analyze` ×30 on 500-line file | inside budget (analysis layer; debounce is frontend policy) |
| Completion p95 ≤100 ms | timed `symbols::complete` | inside budget |
| Hover p95 ≤50 ms | timed `symbols::hover` | inside budget |
| RSS ≤200 MB @10k lines | real `shahin-lsp` + `tasklist`/`/proc` sample | inside budget (single honest sample) |
| Recovery | `lsp_kill` command + bounded auto-restart (≤2) + didOpen replay with latest text | transport 16/16, session 13/13, **live: 2 kill→auto-restart→ready cycles in the Tauri shell** |
| No-compiler mode | existing fallback controls re-verified | `completion_local_fallback_when_not_ready` + status controls green |

## Numbers

- New controls: 6/6 debug (46.7s) + 6/6 release (8.6s)
- `lsp_transport` 16/16 · `npm test` 79/79 · `tsc && vite build` green
- Mutation gate: **4/4 killed, 4/4 restored byte-identical**
  (`tools/mutations/p4-s7-m5-quality-2026-12-30.json`)
- Chains + freeze: see RESULTS §5

## Incidents recorded

- Parallel-agent mutation-gate race → one SURVIVED artifact + two
  residue mutations; resolved by waiting, restoring, re-running clean
  (4/4). Documented in RESULTS §4.
- Two mutation-runner retargets (lib vs bin vs src-tauri) — honest
  SURVIVEDs, documented in manifest notes.

## Not done (next)

- M6 packaging: `externalBin` sidecar + version handshake.
- P5 re-certification of HEAD after P4 closes.
- `CAUTION` remains.
