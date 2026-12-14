# Forensic Log - Shahin Compiler Encoding Incident

## Timeline

| Date | Event |
|------|-------|
| 2026-07-03 | Feature Freeze declared |
| 2026-07-03 | `test_self_host_trace` discovered failing |
| 2026-07-03 | Bulk `replaceAll` incident (Arabic UTF-8 → 0x3F) |
| 2026-07-03 | ~64 tests start failing |
| 2026-07-17 | D1 Classification: 61 Encoding / 2 External / 1 SelfHost |
| 2026-07-18 | D2 Forensic Analysis (this report) |

## Detection

The corruption was detected when `cargo test` showed 64 failures, up from ~2.
Initial investigation revealed runs of '?' characters in Arabic text.

## Classification

- 61/64 failures (95.3%) are Encoding (E1: 0x3F replacement)
- 2/64 failures (3.1%) are External (.sha files missing/corrupted)
- 1/64 failure (1.6%) is SelfHost (pre-existing)

## Evidence Collection

See CORRUPTION_REPORT.md for full evidence (5288 corrupted runs across 57 tests).

### Key Findings

1. **Byte pattern**: Each corrupted run consists of 3+ consecutive 0x3F bytes
2. **Distribution**: Across ~61 test functions, primarily in assertion messages and test code strings
3. **No byte loss in non-Arabic regions**: ASCII, control characters, and Rust keywords are intact
4. **No semantic corruption**: Parser/Semantic/MIR/LLVM all work correctly
5. **Arabic byte range (0xD8-0xDA) replaced by 0x3F**: Bytes that were 0xD8-0xDA followed by 0x80-0xBF (Arabic UTF-8 encoding) were replaced

## Repair Plan

### Phase D3: Encoding Fix
- Fix ONLY the 0x3F bytes in the 61 failing tests
- Do NOT touch Parser/Semantic/MIR/LLVM
- Use automated restoration for high-confidence (>=95%) cases
- Use semi-automated for medium-confidence (80-94%) cases
- Manual restore for low-confidence (<80%) cases

### Phase D4: Remaining Issues
- Fix External failures (.sha files)
- Fix SelfHost (test_self_host_trace)

## Validation

After D3, run:
- `cargo test` (all 596+ tests must pass)
- `cargo test test_self_host_trace` (remaining blocker)

## Prevention

1. `encoding_guard` CI tool: rejects files with 0x3F in Arabic context
2. Updated project policy (see Data Corruption Protocol below)
3. No `replaceAll` without byte-level review

## Data Corruption Protocol (New Policy)

Any data corruption incident must follow these stages:

1. **Detection** — discover the problem
2. **Classification** — classify corruption type
3. **Evidence Collection** — raw bytes, offsets, hex dumps
4. **Repair Plan** — determine fix method
5. **Validation** — verify correctness after fix
6. **Prevention** — guards against recurrence

### Documented via

- CORRUPTION_REPORT.md
- ENCODING_REPORT.md
- FORENSIC_LOG.md
