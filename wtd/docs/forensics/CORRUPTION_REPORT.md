# Corruption Report - Shahin Compiler Encoding Incident

## Executive Summary

**Date:** 2026-07-18
**Analysed Tests:** 57 / 61 encoding failures
**Total 0x3F bytes in affected tests:** 8541
**Total corrupted runs (3+ consecutive 0x3F):** 1634

**By Test Repairability:**
  - Automatic:        1 tests
  - Semi Automatic:   0 tests
  - Manual Required:  56 tests

**By Run Confidence:**
  - High (>=95%):     247 runs
  - Medium (80-94%):  578 runs
  - Low (<80%):       809 runs

**By Corruption Type (runs):**
  - E1 (0x3F replacement): 1634
  - E2 (Mojibake):          0
  - E3 (Mixed corruption):  0
  - E4 (Normalization):     0
  - E5 (Unknown):           0

**By Run Repairability:**
  - Automatic:       247
  - Semi Automatic:  578
  - Manual Required: 809

## Root Cause

A bulk `replaceAll` or sed-like operation replaced Arabic UTF-8 bytes (0xD8-0xDA range)
with ASCII 0x3F ('?'). This affected:

- Doc comments (`///` and `//`) describing modules, functions, and fields in Arabic
- Assertion messages in test code (e.g. `assert!(..., "...")`)
- Test source code embedded in string literals (e.g. `let code = "..."`)

The replacement was character-level, not byte-level: each Arabic UTF-8 character
(which is 2 bytes in UTF-8) was replaced with a single 0x3F byte, causing
a LOSS of byte count. Arabic words that were N characters become N bytes of 0x3F.

Layer: Encoding
Severity: HIGH (affects 61 tests, 0 errors in Parser/Semantic/MIR/LLVM)
Scope: Limited to string literals and comments in test code

## Corruption Type Definitions

| Code | Type | Description |
|------|------|-------------|
| E1 | ASCII 0x3F replacement | Arabic UTF-8 bytes replaced with '?' (each char → one 0x3F) |
| E2 | Mojibake | Wrong encoding applied, producing garbled characters |
| E3 | Mixed corruption | Combination of E1 and E2 or other corruption |
| E4 | Lost normalization | Unicode normalization form changed (e.g. NFC → NFD) |
| E5 | Unknown | Cannot determine original source |

## Detailed Test Analysis

### test_break_in_for (line 2174)

- Status: ANALYZED
- Total 0x3F bytes: 47
- Corrupted runs (3+): 9
- Confidence: H:1 M:6 L:2
- Repairability: Manual Required

  **Run 1** (line 2177, offset 82712, length 4):
  - Location: `string_literal`
  - Hex context: `65 73 74 5f 62 72 65 61 6b 5f 69 6e 5f 66 6f 72 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `...in_for() {
    let code = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2177, offset 82717, length 6):
  - Location: `string_literal`
  - Hex context: `72 65 61 6b 5f 69 6e 5f 66 6f 72 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ????? ? = 0...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2178, offset 82741, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 0
            ??? ? ?? 0 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 2179, offset 82766, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20`
  - Context: `...?() {
            ????? ? = 0 >>>???<<< ? ?? 0 ??? 10 {
             ...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2179, offset 82777, length 3):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... ? = 0
            ??? ? ?? 0 >>>???<<< 10 {
                ??? (? =...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2180, offset 82803, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3f 3f 20 30 20 3f 3f 3f 20 31 30 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...??? ? ?? 0 ??? 10 { >>>???<<< (? == 5) {
                  ...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2181, offset 82839, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 28 3f 20 3d 3d 20 35 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? (? == 5) { >>>????<<< }
                ? = ? + 1...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2185, offset 82918, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...? = ? + 1
            } >>>????<<< (?)
        }
    "#;
    l...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 2189, offset 83020, length 4):
  - Location: `string_literal`
  - Hex context: `63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 62 72 65`
  - Context: `...(result.is_ok(), "break ?? for >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `اكسر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_break_in_while (line 2138)

- Status: ANALYZED
- Total 0x3F bytes: 44
- Corrupted runs (3+): 8
- Confidence: H:1 M:5 L:2
- Repairability: Manual Required

  **Run 1** (line 2141, offset 81894, length 4):
  - Location: `string_literal`
  - Hex context: `74 5f 62 72 65 61 6b 5f 69 6e 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `..._while() {
    let code = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2141, offset 81899, length 6):
  - Location: `string_literal`
  - Hex context: `61 6b 5f 69 6e 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ????? ? = 0...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2142, offset 81923, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 0
            ????? (? < ...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2143, offset 81948, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20`
  - Context: `...?() {
            ????? ? = 0 >>>?????<<< (? < 10) {
                ??...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2144, offset 81982, length 3):
  - Location: `string_literal`
  - Hex context: `20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 28 3f 20 3c 20 31 30 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ????? (? < 10) { >>>???<<< (? == 5) {
                  ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 2145, offset 82018, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 28 3f 20 3d 3d 20 35 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? (? == 5) { >>>????<<< }
                ? = ? + 1...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2149, offset 82097, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...? = ? + 1
            } >>>????<<< (?)
        }
    "#;
    l...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2153, offset 82201, length 4):
  - Location: `string_literal`
  - Hex context: `64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 62 72 65 61 6b`
  - Context: `...esult.is_ok(), "break ?? while >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `اكسر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_continue_in_for (line 2192)

- Status: ANALYZED
- Total 0x3F bytes: 39
- Corrupted runs (3+): 8
- Confidence: H:1 M:6 L:1
- Repairability: Manual Required

  **Run 1** (line 2195, offset 83120, length 4):
  - Location: `string_literal`
  - Hex context: `5f 63 6f 6e 74 69 6e 75 65 5f 69 6e 5f 66 6f 72 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `...in_for() {
    let code = r#" >>>????<<< ??????() {
            ??? ? ...`
  - Expected: `اكمل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2195, offset 83125, length 6):
  - Location: `string_literal`
  - Hex context: `69 6e 75 65 5f 69 6e 5f 66 6f 72 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ??? ? ?? 0 ?...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2196, offset 83149, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>???<<< ? ?? 0 ??? 10 {
             ...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2196, offset 83160, length 3):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??() {
            ??? ? ?? 0 >>>???<<< 10 {
                ??? (? <...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2197, offset 83186, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3f 3f 20 30 20 3f 3f 3f 20 31 30 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...??? ? ?? 0 ??? 10 { >>>???<<< (? < 5) {
                   ...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2198, offset 83221, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 28 3f 20 3c 20 35 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? (? < 5) { >>>????<<< }
                ????(?)...`
  - Expected: `اكمل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2200, offset 83262, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...????
                } >>>????<<< (?)
            }
        }...`
  - Expected: `اكمل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2205, offset 83382, length 4):
  - Location: `string_literal`
  - Hex context: `65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 63 6f 6e 74 69 6e`
  - Context: `...sult.is_ok(), "continue ?? for >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `أكمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_continue_in_while (line 2156)

- Status: ANALYZED
- Total 0x3F bytes: 44
- Corrupted runs (3+): 8
- Confidence: H:1 M:5 L:2
- Repairability: Manual Required

  **Run 1** (line 2159, offset 82303, length 4):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 69 6e 75 65 5f 69 6e 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `..._while() {
    let code = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `اكمل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2159, offset 82308, length 6):
  - Location: `string_literal`
  - Hex context: `75 65 5f 69 6e 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ????? ? = 0...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2160, offset 82332, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 0
            ????? (? < ...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2161, offset 82357, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20`
  - Context: `...?() {
            ????? ? = 0 >>>?????<<< (? < 3) {
                ? =...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2163, offset 82417, length 3):
  - Location: `string_literal`
  - Hex context: `20 33 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20`
  - Context: `...) {
                ? = ? + 1 >>>???<<< (? < 2) {
                   ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 2164, offset 82452, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 28 3f 20 3c 20 32 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? (? < 2) { >>>????<<< }
                ????(?)...`
  - Expected: `اكمل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2166, offset 82493, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...????
                } >>>????<<< (?)
            }
        }...`
  - Expected: `اكمل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2171, offset 82615, length 4):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 63 6f 6e 74 69 6e 75 65`
  - Context: `...lt.is_ok(), "continue ?? while >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `أكمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_enum_variants_debug (line 2497)

- Status: ANALYZED
- Total 0x3F bytes: 70
- Corrupted runs (3+): 16
- Confidence: H:0 M:9 L:7
- Repairability: Manual Required

  **Run 1** (line 2507, offset 133170, length 3):
  - Location: `string_literal`
  - Hex context: `66 6e 20 74 65 73 74 5f 65 6e 75 6d 5f 76 61 72 69 61 6e 74 73 5f 64 65 62 75 67 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74`
  - Context: `...s_debug() {
    let input = " >>>???<<< ????? {
    ????(???: ??),
 ...`
  - Expected: `نوع`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2507, offset 133174, length 5):
  - Location: `string_literal`
  - Hex context: `65 73 74 5f 65 6e 75 6d 5f 76 61 72 69 61 6e 74 73 5f 64 65 62 75 67 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 69 6e 70`
  - Context: `...ebug() {
    let input = "??? >>>?????<<< {
    ????(???: ??),
    ???...`
  - Expected: `متغير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 2508, offset 133187, length 4):
  - Location: `string_literal`
  - Hex context: `61 6e 74 73 5f 64 65 62 75 67 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 69 6e 70 75 74 20 3d 20 22 3f 3f 3f 20 3f 3f 3f`
  - Context: `...
    let input = "??? ????? { >>>????<<< (???: ??),
    ???(????: ???)...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 2508, offset 133192, length 3):
  - Location: `string_literal`
  - Hex context: `64 65 62 75 67 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 69 6e 70 75 74 20 3d 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 0d`
  - Context: `...nput = "??? ????? {
    ????( >>>???<<< : ??),
    ???(????: ???),
 ...`
  - Expected: `نوع`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2509, offset 133207, length 3):
  - Location: `string_literal`
  - Hex context: `6c 65 74 20 69 6e 70 75 74 20 3d 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 3f 3f 3f 3f 28 3f 3f 3f 3a 20`
  - Context: `...?? ????? {
    ????(???: ??), >>>???<<< (????: ???),
    ???_????(???...`
  - Expected: `نوع`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2509, offset 133211, length 4):
  - Location: `string_literal`
  - Hex context: `69 6e 70 75 74 20 3d 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 2c`
  - Context: `...
    ????(???: ??),
    ???( >>>????<<< : ???),
    ???_????(????: ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 2509, offset 133217, length 3):
  - Location: `string_literal`
  - Hex context: `3d 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20`
  - Context: `... ????(???: ??),
    ???(????: >>>???<<< ),
    ???_????(????: ????),...`
  - Expected: `نوع`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2510, offset 133228, length 3):
  - Location: `string_literal`
  - Hex context: `3f 20 7b 0d 0a 20 20 20 20 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f`
  - Context: `...???: ??),
    ???(????: ???), >>>???<<< _????(????: ????),
    ??(???...`
  - Expected: `نوع`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 2510, offset 133232, length 4):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 29 2c`
  - Context: `...
    ???(????: ???),
    ???_ >>>????<<< (????: ????),
    ??(????: ??...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 2510, offset 133237, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 29 2c 0d 0a 20 20 20`
  - Context: `...???(????: ???),
    ???_????( >>>????<<< : ????),
    ??(????: ??),
 ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 2510, offset 133243, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 5f 3f`
  - Context: `...???: ???),
    ???_????(????: >>>????<<< ),
    ??(????: ??),
    ???...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 2511, offset 133258, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 3f 29`
  - Context: `...???_????(????: ????),
    ??( >>>????<<< : ??),
    ?????_????,
    ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 2512, offset 133274, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 28 3f 3f 3f 3f 3a 20`
  - Context: `...???: ????),
    ??(????: ??), >>>?????<<< _????,
    ?????_?????,
}
"...`
  - Expected: `متغير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 2512, offset 133280, length 4):
  - Location: `string_literal`
  - Hex context: `3f 5f 3f 3f 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a`
  - Context: `...
    ??(????: ??),
    ?????_ >>>????<<< ,
    ?????_?????,
}
";
  ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 2513, offset 133291, length 5):
  - Location: `string_literal`
  - Hex context: `3a 20 3f 3f 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...??(????: ??),
    ?????_????, >>>?????<<< _?????,
}
";
    let lexer ...`
  - Expected: `متغير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 2513, offset 133297, length 5):
  - Location: `string_literal`
  - Hex context: `29 2c 0d 0a 20 20 20 20 3f 3f 28 3f 3f 3f 3f 3a 20 3f 3f 29 2c 0d 0a 20 20 20 20 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 2c 0d 0a`
  - Context: `...,
    ?????_????,
    ?????_ >>>?????<<< ,
}
";
    let lexer = crat...`
  - Expected: `متغير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_signature_validator_catches_missing_signature (line 2466)

- Status: ANALYZED
- Total 0x3F bytes: 98
- Corrupted runs (3+): 18
- Confidence: H:3 M:4 L:11
- Repairability: Manual Required

  **Run 1** (line 2469, offset 131801, length 4):
  - Location: `string_literal`
  - Hex context: `73 69 6e 67 5f 73 69 67 6e 61 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22`
  - Context: `...ture() {
    let source = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `مدقق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2469, offset 131806, length 6):
  - Location: `string_literal`
  - Hex context: `73 69 67 6e 61 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...let source = r#"
        ???? >>>??????<<< () {
            ????? ? = 10...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2470, offset 131830, length 5):
  - Location: `string_literal`
  - Hex context: `6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 10
        }
    "#;
  ...`
  - Expected: `التقط`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2489, offset 132601, length 6):
  - Location: `string_literal`
  - Hex context: `6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 21 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `... assert!(!errors.is_empty(), " >>>??????<<< ??? ?? ????? ?????? ??????? ??...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 2489, offset 132608, length 3):
  - Location: `string_literal`
  - Hex context: `72 72 6f 72 73 28 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 21 65 72 72 6f 72 73 2e 69 73 5f 65 6d 70 74 79 28 29`
  - Context: `...t!(!errors.is_empty(), "?????? >>>???<<< ?? ????? ?????? ??????? ???? ?...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 2489, offset 132615, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 21 65 72 72 6f 72 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 3f`
  - Context: `...ors.is_empty(), "?????? ??? ?? >>>?????<<< ?????? ??????? ???? ??? ?????"...`
  - Expected: `التقط`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 2489, offset 132621, length 6):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 21 65 72 72 6f 72 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `..._empty(), "?????? ??? ?? ????? >>>??????<<< ??????? ???? ??? ?????");
   ...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 2489, offset 132628, length 7):
  - Location: `string_literal`
  - Hex context: `21 28 21 65 72 72 6f 72 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...), "?????? ??? ?? ????? ?????? >>>???????<<< ???? ??? ?????");
    assert!...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 2489, offset 132636, length 4):
  - Location: `string_literal`
  - Hex context: `73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...?? ??? ?? ????? ?????? ??????? >>>????<<< ??? ?????");
    assert!(
  ...`
  - Expected: `مدقق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 2489, offset 132641, length 3):
  - Location: `string_literal`
  - Hex context: `65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...? ?? ????? ?????? ??????? ???? >>>???<<< ?????");
    assert!(
      ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 2489, offset 132645, length 5):
  - Location: `string_literal`
  - Hex context: `79 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `... ????? ?????? ??????? ???? ??? >>>?????<<< ");
    assert!(
        err...`
  - Expected: `التقط`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 2492, offset 132753, length 3):
  - Location: `string_literal`
  - Hex context: `6e 74 61 69 6e 73 28 22 4d 69 73 73 69 6e 67 20 6f 77 6e 65 72 73 68 69 70 20 73 69 67 6e 61 74 75 72 65 22 29 29 2c 0d`
  - Context: `...rship signature")),
        " >>>???<<< ?? ????? ??????? ??? ????? ???...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 2492, offset 132760, length 5):
  - Location: `string_literal`
  - Hex context: `22 4d 69 73 73 69 6e 67 20 6f 77 6e 65 72 73 68 69 70 20 73 69 67 6e 61 74 75 72 65 22 29 29 2c 0d 0a 20 20 20 20 20 20`
  - Context: `...signature")),
        "??? ?? >>>?????<<< ??????? ??? ????? ??????? ????...`
  - Expected: `التقط`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 2492, offset 132766, length 7):
  - Location: `string_literal`
  - Hex context: `6e 67 20 6f 77 6e 65 72 73 68 69 70 20 73 69 67 6e 61 74 75 72 65 22 29 29 2c 0d 0a 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `...ure")),
        "??? ?? ????? >>>???????<<< ??? ????? ??????? ???????: {:?...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 2492, offset 132774, length 3):
  - Location: `string_literal`
  - Hex context: `73 68 69 70 20 73 69 67 6e 61 74 75 72 65 22 29 29 2c 0d 0a 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f`
  - Context: `...
        "??? ?? ????? ??????? >>>???<<< ????? ??????? ???????: {:?}",...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 2492, offset 132778, length 5):
  - Location: `string_literal`
  - Hex context: `20 73 69 67 6e 61 74 75 72 65 22 29 29 2c 0d 0a 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...     "??? ?? ????? ??????? ??? >>>?????<<< ??????? ???????: {:?}",
     ...`
  - Expected: `التقط`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 2492, offset 132784, length 7):
  - Location: `string_literal`
  - Hex context: `74 75 72 65 22 29 29 2c 0d 0a 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20`
  - Context: `...??? ?? ????? ??????? ??? ????? >>>???????<<< ???????: {:?}",
        error...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 2492, offset 132792, length 7):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...???? ??????? ??? ????? ??????? >>>???????<<< : {:?}",
        errors
    ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_signature_validator_passes_for_normal_program (line 2455)

- Status: ANALYZED
- Total 0x3F bytes: 43
- Corrupted runs (3+): 8
- Confidence: H:3 M:2 L:3
- Repairability: Manual Required

  **Run 1** (line 2458, offset 131517, length 4):
  - Location: `string_literal`
  - Hex context: `6e 6f 72 6d 61 6c 5f 70 72 6f 67 72 61 6d 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22`
  - Context: `...gram() {
    let source = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `مدقق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2458, offset 131522, length 6):
  - Location: `string_literal`
  - Hex context: `6c 5f 70 72 6f 67 72 61 6d 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...let source = r#"
        ???? >>>??????<<< () {
            ????? ? = 10...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2459, offset 131546, length 5):
  - Location: `string_literal`
  - Hex context: `6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 10
        }
    "#;
  ...`
  - Expected: `توقيع`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2463, offset 131642, length 6):
  - Location: `string_literal`
  - Hex context: `6c 74 20 3d 20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...
    assert!(result.is_ok(), " >>>??????<<< ???? ??? ?? ????? ??????: {:?}...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 2463, offset 131649, length 4):
  - Location: `string_literal`
  - Hex context: `65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29`
  - Context: `...ssert!(result.is_ok(), "?????? >>>????<<< ??? ?? ????? ??????: {:?}", re...`
  - Expected: `مدقق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 6** (line 2463, offset 131654, length 3):
  - Location: `string_literal`
  - Hex context: `6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f`
  - Context: `...!(result.is_ok(), "?????? ???? >>>???<<< ?? ????? ??????: {:?}", result...`
  - Expected: `لكل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 2463, offset 131661, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...t.is_ok(), "?????? ???? ??? ?? >>>?????<<< ??????: {:?}", result.err());...`
  - Expected: `توقيع`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 2463, offset 131667, length 6):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...k(), "?????? ???? ??? ?? ????? >>>??????<<< : {:?}", result.err());
}

...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_switch_basic (line 2230)

- Status: ANALYZED
- Total 0x3F bytes: 79
- Corrupted runs (3+): 17
- Confidence: H:3 M:12 L:2
- Repairability: Manual Required

  **Run 1** (line 2233, offset 83945, length 4):
  - Location: `string_literal`
  - Hex context: `65 73 74 5f 73 77 69 74 63 68 5f 62 61 73 69 63 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `..._basic() {
    let code = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2233, offset 83950, length 6):
  - Location: `string_literal`
  - Hex context: `77 69 74 63 68 5f 62 61 73 69 63 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ????? ? = 2...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2234, offset 83974, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 2
            ???? (?) {...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2235, offset 83999, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 32 0d 0a 20 20`
  - Context: `...?() {
            ????? ? = 2 >>>????<<< (?) {
                ???? 1 ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2236, offset 84027, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 3d 20 32 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 28 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `... ? = 2
            ???? (?) { >>>????<<< 1 {
                    ????(...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2237, offset 84057, length 4):
  - Location: `string_literal`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 31 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...{
                ???? 1 { >>>????<<< ("????")
                }
 ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2237, offset 84063, length 4):
  - Location: `block_comment`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 31 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>????<<< ")
                }
       ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2239, offset 84106, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...???("????")
                } >>>????<<< 2 {
                    ????(...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 2240, offset 84136, length 4):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...}
                ???? 2 { >>>????<<< ("?????")
                }
...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 2240, offset 84142, length 5):
  - Location: `block_comment`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>?????<<< ")
                }
       ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 2242, offset 84186, length 7):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...??("?????")
                } >>>???????<<< {
                    ????("?...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 2243, offset 84217, length 4):
  - Location: `string_literal`
  - Hex context: `7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...}
                ??????? { >>>????<<< ("??? ?????")
               ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 2243, offset 84223, length 3):
  - Location: `block_comment`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>???<<< ?????")
                }
  ...`
  - Expected: `حسب`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 2243, offset 84227, length 5):
  - Location: `block_comment`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...
                    ????("??? >>>?????<<< ")
                }
       ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 2249, offset 84350, length 4):
  - Location: `string_literal`
  - Hex context: `73 75 6c 74 20 3d 20 63 68 65 63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...
    assert!(result.is_ok(), " >>>????<<< ????? ????: {:?}", result.err(...`
  - Expected: `اختر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 2249, offset 84355, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 63 68 65 63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b`
  - Context: `... assert!(result.is_ok(), "???? >>>?????<<< ????: {:?}", result.err());
}...`
  - Expected: `أساسي`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 2249, offset 84361, length 4):
  - Location: `string_literal`
  - Hex context: `6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "???? ????? >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `اختر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_switch_no_default (line 2287)

- Status: ANALYZED
- Total 0x3F bytes: 66
- Corrupted runs (3+): 14
- Confidence: H:4 M:7 L:3
- Repairability: Manual Required

  **Run 1** (line 2290, offset 85271, length 4):
  - Location: `string_literal`
  - Hex context: `77 69 74 63 68 5f 6e 6f 5f 64 65 66 61 75 6c 74 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `...efault() {
    let code = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2290, offset 85276, length 6):
  - Location: `string_literal`
  - Hex context: `5f 6e 6f 5f 64 65 66 61 75 6c 74 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ????? ? = 5...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2291, offset 85300, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 5
            ???? (?) {...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 2292, offset 85325, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...?() {
            ????? ? = 5 >>>????<<< (?) {
                ???? 1 ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2293, offset 85353, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 28 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `... ? = 5
            ???? (?) { >>>????<<< 1 {
                    ????(...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2294, offset 85383, length 4):
  - Location: `string_literal`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 31 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...{
                ???? 1 { >>>????<<< ("????")
                }
 ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2294, offset 85389, length 4):
  - Location: `block_comment`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 31 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>????<<< ")
                }
       ...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2296, offset 85432, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...???("????")
                } >>>????<<< 2 {
                    ????(...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 2297, offset 85462, length 4):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...}
                ???? 2 { >>>????<<< ("?????")
                }
...`
  - Expected: `اختر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 2297, offset 85468, length 5):
  - Location: `block_comment`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>?????<<< ")
                }
       ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 2303, offset 85591, length 4):
  - Location: `string_literal`
  - Hex context: `73 75 6c 74 20 3d 20 63 68 65 63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...
    assert!(result.is_ok(), " >>>????<<< ???? ??????? ????: {:?}", resu...`
  - Expected: `اختر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 2303, offset 85596, length 4):
  - Location: `string_literal`
  - Hex context: `3d 20 63 68 65 63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b`
  - Context: `... assert!(result.is_ok(), "???? >>>????<<< ??????? ????: {:?}", result.er...`
  - Expected: `اختر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 2303, offset 85601, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22`
  - Context: `...rt!(result.is_ok(), "???? ???? >>>???????<<< ????: {:?}", result.err());
}...`
  - Expected: `افتراضي`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 2303, offset 85609, length 4):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...lt.is_ok(), "???? ???? ??????? >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `اختر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_switch_with_break_in_loop (line 2306)

- Status: ANALYZED
- Total 0x3F bytes: 65
- Corrupted runs (3+): 12
- Confidence: H:4 M:4 L:4
- Repairability: Manual Required

  **Run 1** (line 2309, offset 85719, length 4):
  - Location: `string_literal`
  - Hex context: `74 68 5f 62 72 65 61 6b 5f 69 6e 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22`
  - Context: `...n_loop() {
    let code = r#" >>>????<<< ??????() {
            ????? ...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2309, offset 85724, length 6):
  - Location: `string_literal`
  - Hex context: `65 61 6b 5f 69 6e 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20`
  - Context: `...  let code = r#"
        ???? >>>??????<<< () {
            ????? ? = 0...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 2310, offset 85748, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20`
  - Context: `...= r#"
        ???? ??????() { >>>?????<<< ? = 0
            ????? (? < ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 2311, offset 85773, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20`
  - Context: `...?() {
            ????? ? = 0 >>>?????<<< (? < 10) {
                ??...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 2312, offset 85807, length 4):
  - Location: `string_literal`
  - Hex context: `20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 28 3f 20 3c 20 31 30 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ????? (? < 10) { >>>????<<< (?) {
                    ???...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2313, offset 85839, length 4):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 28 3f 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...???? (?) { >>>????<<< 5 {
                        ?...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2314, offset 85873, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 35 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...???? 5 { >>>????<<< }
                    ?????...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2316, offset 85922, length 7):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????
                    } >>>???????<<< {
                        ? =...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 2324, offset 86105, length 4):
  - Location: `string_literal`
  - Hex context: `73 75 6c 74 20 3d 20 63 68 65 63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...
    assert!(result.is_ok(), " >>>????<<< ?? ???? ?? ???? ????: {:?}", r...`
  - Expected: `اكسر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 2324, offset 86113, length 4):
  - Location: `string_literal`
  - Hex context: `68 65 63 6b 28 63 6f 64 65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c`
  - Context: `...sert!(result.is_ok(), "???? ?? >>>????<<< ?? ???? ????: {:?}", result.er...`
  - Expected: `اكسر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 2324, offset 86121, length 4):
  - Location: `string_literal`
  - Hex context: `65 29 3b 0d 0a 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "???? ?? ???? ?? >>>????<<< ????: {:?}", result.err());
}...`
  - Expected: `اكسر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 2324, offset 86126, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...is_ok(), "???? ?? ???? ?? ???? >>>????<<< : {:?}", result.err());
}

...`
  - Expected: `اكسر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_array_extern_declarations_check (line 1765)

- Status: ANALYZED
- Total 0x3F bytes: 247
- Corrupted runs (3+): 49
- Confidence: H:3 M:20 L:26
- Repairability: Manual Required

  **Run 1** (line 1767, offset 67358, length 6):
  - Location: `comment`
  - Hex context: `74 5f 61 72 72 61 79 5f 65 78 74 65 72 6e 5f 64 65 63 6c 61 72 61 74 69 6f 6e 73 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20`
  - Context: `...arations_check() {
        // >>>??????<<< ????? ???????? ???? ????????? ...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1767, offset 67365, length 5):
  - Location: `comment`
  - Hex context: `5f 65 78 74 65 72 6e 5f 64 65 63 6c 61 72 61 74 69 6f 6e 73 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...s_check() {
        // ?????? >>>?????<<< ???????? ???? ????????? ??????...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1767, offset 67371, length 8):
  - Location: `comment`
  - Hex context: `6e 5f 64 65 63 6c 61 72 61 74 69 6f 6e 73 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...k() {
        // ?????? ????? >>>????????<<< ???? ????????? ????????
     ...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1767, offset 67380, length 4):
  - Location: `comment`
  - Hex context: `74 69 6f 6e 73 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...      // ?????? ????? ???????? >>>????<<< ????????? ????????
        le...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1767, offset 67385, length 9):
  - Location: `comment`
  - Hex context: `5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `... // ?????? ????? ???????? ???? >>>?????????<<< ????????
        let source =...`
  - Expected: `يحتوي_على`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1767, offset 67395, length 8):
  - Location: `comment`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20`
  - Context: `... ????? ???????? ???? ????????? >>>????????<<< let source = r#"
            ...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1769, offset 67443, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1769, offset 67449, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1769, offset 67454, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1769, offset 67461, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1769, offset 67467, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1769, offset 67472, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1769, offset 67480, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_????(?: &???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1770, offset 67500, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_????(?: &??????, ?...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1770, offset 67506, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_????(?: &??????, ????: ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1770, offset 67511, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _????(?: &??????, ????: ???) -...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1770, offset 67518, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>????<<< (?: &??????, ????: ???) -> ???...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1770, offset 67527, length 6):
  - Location: `string_literal`
  - Hex context: `2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...   ????? ???? ??????_????(?: & >>>??????<<< , ????: ???) -> ???
         ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1770, offset 67535, length 4):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a`
  - Context: `...? ???? ??????_????(?: &??????, >>>????<<< : ???) -> ???
            ???...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1770, offset 67541, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `... ??????_????(?: &??????, ????: >>>???<<< ) -> ???
            ????? ??...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1770, offset 67549, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f`
  - Context: `...????(?: &??????, ????: ???) -> >>>???<<< ????? ???? ??????_???(?: &????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1771, offset 67566, length 5):
  - Location: `string_literal`
  - Hex context: `3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20`
  - Context: `...(?: &??????, ????: ???) -> ??? >>>?????<<< ???? ??????_???(?: &??????, ??...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1771, offset 67572, length 4):
  - Location: `string_literal`
  - Hex context: `28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???) -> ???
            ????? >>>????<<< ??????_???(?: &??????, ????: ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1771, offset 67577, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...-> ???
            ????? ???? >>>??????<<< _???(?: &??????, ????: ???, ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 25** (line 1771, offset 67584, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????, ????: ???, ????: ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1771, offset 67592, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< , ????: ???, ????: ???)
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1771, offset 67600, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a`
  - Context: `...?? ???? ??????_???(?: &??????, >>>????<<< : ???, ????: ???)
           ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1771, offset 67606, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `...? ??????_???(?: &??????, ????: >>>???<<< , ????: ???)
            ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 1771, offset 67611, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f`
  - Context: `...???_???(?: &??????, ????: ???, >>>????<<< : ???)
            ????? ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 1771, offset 67617, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f`
  - Context: `...?(?: &??????, ????: ???, ????: >>>???<<< )
            ????? ???? ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1772, offset 67635, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20`
  - Context: `...&??????, ????: ???, ????: ???) >>>?????<<< ???? ??????_???(?: &??????) ->...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 32** (line 1772, offset 67641, length 4):
  - Location: `string_literal`
  - Hex context: `26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ????: ???)
            ????? >>>????<<< ??????_???(?: &??????) -> ???...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 1772, offset 67646, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...: ???)
            ????? ???? >>>??????<<< _???(?: &??????) -> ???

   ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 34** (line 1772, offset 67653, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????) -> ???

       ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 35** (line 1772, offset 67661, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< ) -> ???

            ???? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 36** (line 1772, offset 67672, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f`
  - Context: `...???? ??????_???(?: &??????) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 37** (line 1774, offset 67691, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `... ??????_???(?: &??????) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 1774, offset 67696, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1775, offset 67724, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(5)
         ...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 1775, offset 67734, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(5)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 41** (line 1775, offset 67741, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (5)
                ????? ? =...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 42** (line 1776, offset 67767, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(5) >>>?????<<< ? = ??????_???(?)
           ...`
  - Expected: `خارجي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 43** (line 1776, offset 67777, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...(5)
                ????? ? = >>>??????<<< _???(?)
                ????(...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 44** (line 1776, offset 67784, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>???<<< (?)
                ????(?)
...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 45** (line 1777, offset 67808, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_???(?) >>>????<<< (?)
            }
        "#...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 46** (line 1781, offset 67915, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????? ?????????: {:?}",...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1781, offset 67919, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????? ?????????: {:?}", result...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 48** (line 1781, offset 67926, length 5):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????<<< ?????????: {:?}", result.err()...`
  - Expected: `خارجي`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 49** (line 1781, offset 67932, length 9):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f`
  - Context: `...ult.is_ok(), "??? ?????? ????? >>>?????????<<< : {:?}", result.err());
    }...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_for_loop (line 1845)

- Status: ANALYZED
- Total 0x3F bytes: 281
- Corrupted runs (3+): 58
- Confidence: H:4 M:25 L:29
- Repairability: Manual Required

  **Run 1** (line 1847, offset 70187, length 6):
  - Location: `comment`
  - Hex context: `74 65 73 74 5d 0d 0a 20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 66 6f 72 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20`
  - Context: `...array_for_loop() {
        // >>>??????<<< ????????? ?? ???? ???
       ...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1847, offset 70194, length 9):
  - Location: `comment`
  - Hex context: `20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 66 6f 72 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...or_loop() {
        // ?????? >>>?????????<<< ?? ???? ???
        let sourc...`
  - Expected: `يحتوي_على`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1847, offset 70207, length 4):
  - Location: `comment`
  - Hex context: `72 72 61 79 5f 66 6f 72 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...        // ?????? ????????? ?? >>>????<<< ???
        let source = r#"...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1847, offset 70212, length 3):
  - Location: `comment`
  - Hex context: `66 6f 72 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...   // ?????? ????????? ?? ???? >>>???<<< let source = r#"
            ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1849, offset 70255, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `... ???
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1849, offset 70261, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1849, offset 70266, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1849, offset 70273, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1849, offset 70279, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1849, offset 70284, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1849, offset 70292, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1850, offset 70312, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????, ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1850, offset 70318, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????, ????: ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1850, offset 70323, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????, ????: ???, ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1850, offset 70330, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????, ????: ???, ????: ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1850, offset 70338, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< , ????: ???, ????: ???)
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1850, offset 70346, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a`
  - Context: `...?? ???? ??????_???(?: &??????, >>>????<<< : ???, ????: ???)
           ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1850, offset 70352, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `...? ??????_???(?: &??????, ????: >>>???<<< , ????: ???)
            ????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1850, offset 70357, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f`
  - Context: `...???_???(?: &??????, ????: ???, >>>????<<< : ???)
            ????? ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1850, offset 70363, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f`
  - Context: `...?(?: &??????, ????: ???, ????: >>>???<<< )
            ????? ???? ????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1851, offset 70381, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20`
  - Context: `...&??????, ????: ???, ????: ???) >>>?????<<< ???? ??????_????(?: &??????, ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1851, offset 70387, length 4):
  - Location: `string_literal`
  - Hex context: `26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ????: ???)
            ????? >>>????<<< ??????_????(?: &??????, ????: ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1851, offset 70392, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...: ???)
            ????? ???? >>>??????<<< _????(?: &??????, ????: ???) -...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 1851, offset 70399, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>????<<< (?: &??????, ????: ???) -> ???...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1851, offset 70408, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...   ????? ???? ??????_????(?: & >>>??????<<< , ????: ???) -> ???

       ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1851, offset 70416, length 4):
  - Location: `string_literal`
  - Hex context: `29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a`
  - Context: `...? ???? ??????_????(?: &??????, >>>????<<< : ???) -> ???

            ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 1851, offset 70422, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `... ??????_????(?: &??????, ????: >>>???<<< ) -> ???

            ???? ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1851, offset 70430, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f`
  - Context: `...????(?: &??????, ????: ???) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1853, offset 70449, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `...(?: &??????, ????: ???) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 1853, offset 70454, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 31** (line 1854, offset 70482, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(3)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1854, offset 70492, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(3)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 33** (line 1854, offset 70499, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (3)
                ??????_??...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 1855, offset 70525, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(3) >>>??????<<< _???(?, 0, 100)
             ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1855, offset 70532, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??(3)
                ??????_ >>>???<<< (?, 0, 100)
                ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 36** (line 1856, offset 70564, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 0, 100) >>>??????<<< _???(?, 1, 200)
             ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 37** (line 1856, offset 70571, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... 100)
                ??????_ >>>???<<< (?, 1, 200)
                ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 38** (line 1857, offset 70603, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 1, 200) >>>??????<<< _???(?, 2, 300)
             ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1857, offset 70610, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... 200)
                ??????_ >>>???<<< (?, 2, 300)
                ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 1858, offset 70642, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 2, 300) >>>?????<<< ????? = 0
                ???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 41** (line 1858, offset 70648, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...2, 300)
                ????? >>>?????<<< = 0
                ??? ???? ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 42** (line 1859, offset 70675, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ????? = 0 >>>???<<< ???? ?? 0 ??? 2 {
           ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 43** (line 1859, offset 70679, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????? = 0
                ??? >>>????<<< ?? 0 ??? 2 {
                ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 44** (line 1859, offset 70689, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20`
  - Context: `...
                ??? ???? ?? 0 >>>???<<< 2 {
                    ?????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 45** (line 1860, offset 70718, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 20 30 20 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ???? ?? 0 ??? 2 { >>>?????<<< ???? = ??????_????(?, ????)...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 46** (line 1860, offset 70724, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 20 30 20 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...2 {
                    ????? >>>????<<< = ??????_????(?, ????)
      ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1860, offset 70731, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 20 30 20 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f`
  - Context: `...                  ????? ???? = >>>??????<<< _????(?, ????)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 48** (line 1860, offset 70738, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 20 32 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...          ????? ???? = ??????_ >>>????<<< (?, ????)
                   ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 49** (line 1860, offset 70746, length 4):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 3f`
  - Context: `...????? ???? = ??????_????(?, >>>????<<< )
                    ????? =...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 50** (line 1861, offset 70773, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...???? = ??????_????(?, ????) >>>?????<<< = ????? + ????
              ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 51** (line 1861, offset 70781, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...)
                    ????? = >>>?????<<< + ????
                }
   ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 52** (line 1861, offset 70789, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 28 3f 2c 20 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20`
  - Context: `...               ????? = ????? + >>>????<<< }
                ????(?????)...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 53** (line 1863, offset 70830, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 2b 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...???? + ????
                } >>>????<<< (?????)
            }
      ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 54** (line 1863, offset 70835, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 2b 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
                ????( >>>?????<<< )
            }
        "#;...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 55** (line 1867, offset 70941, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????????? ?? ???: {:?}"...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 56** (line 1867, offset 70945, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????????? ?? ???: {:?}", resul...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 57** (line 1867, offset 70952, length 9):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????????<<< ?? ???: {:?}", result.err());...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 58** (line 1867, offset 70965, length 3):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...ok(), "??? ?????? ????????? ?? >>>???<<< : {:?}", result.err());
    }...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_array_full_pipeline (line 1905)

- Status: ANALYZED
- Total 0x3F bytes: 397
- Corrupted runs (3+): 80
- Confidence: H:3 M:30 L:47
- Repairability: Manual Required

  **Run 1** (line 1907, offset 72197, length 6):
  - Location: `comment`
  - Hex context: `65 73 74 5f 61 72 72 61 79 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20`
  - Context: `...line_multi_use() {
        // >>>??????<<< ?????? ?????? ???????? ???????...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1907, offset 72204, length 6):
  - Location: `comment`
  - Hex context: `61 79 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...lti_use() {
        // ?????? >>>??????<<< ?????? ???????? ???????? ??? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1907, offset 72211, length 6):
  - Location: `comment`
  - Hex context: `5f 70 69 70 65 6c 69 6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>??????<<< ???????? ???????? ??? ???? (MI...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1907, offset 72218, length 8):
  - Location: `comment`
  - Hex context: `6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...       // ?????? ?????? ?????? >>>????????<<< ???????? ??? ???? (MIR+IR)
  ...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1907, offset 72227, length 8):
  - Location: `comment`
  - Hex context: `75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `... ?????? ?????? ?????? ???????? >>>????????<<< ??? ???? (MIR+IR)
        let...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1907, offset 72236, length 3):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...????? ?????? ???????? ???????? >>>???<<< ???? (MIR+IR)
        let cod...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1907, offset 72240, length 4):
  - Location: `comment`
  - Hex context: `20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...? ?????? ???????? ???????? ??? >>>????<<< (MIR+IR)
        let code = r...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1909, offset 72291, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 28 4d 49 52 2b 49 52 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...IR+IR)
        let code = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1909, offset 72297, length 4):
  - Location: `string_literal`
  - Hex context: `49 52 2b 49 52 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... code = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1909, offset 72302, length 6):
  - Location: `string_literal`
  - Hex context: `29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1909, offset 72309, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1909, offset 72315, length 3):
  - Location: `string_literal`
  - Hex context: `74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1909, offset 72320, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1909, offset 72328, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1910, offset 72348, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????, ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1910, offset 72354, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????, ????: ?...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1910, offset 72359, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????, ????: ???, ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1910, offset 72366, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????, ????: ???, ????: ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1910, offset 72374, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< , ????: ???, ????: ???)
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1910, offset 72382, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a`
  - Context: `...?? ???? ??????_???(?: &??????, >>>????<<< : ???, ????: ???)
           ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1910, offset 72388, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `...? ??????_???(?: &??????, ????: >>>???<<< , ????: ???)
            ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1910, offset 72393, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f`
  - Context: `...???_???(?: &??????, ????: ???, >>>????<<< : ???)
            ????? ????...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1910, offset 72399, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f`
  - Context: `...?(?: &??????, ????: ???, ????: >>>???<<< )
            ????? ???? ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1911, offset 72417, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20`
  - Context: `...&??????, ????: ???, ????: ???) >>>?????<<< ???? ??????_????(?: &??????, ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1911, offset 72423, length 4):
  - Location: `string_literal`
  - Hex context: `26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ????: ???)
            ????? >>>????<<< ??????_????(?: &??????, ????: ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1911, offset 72428, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...: ???)
            ????? ???? >>>??????<<< _????(?: &??????, ????: ???) -...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1911, offset 72435, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>????<<< (?: &??????, ????: ???) -> ???...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1911, offset 72444, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...   ????? ???? ??????_????(?: & >>>??????<<< , ????: ???) -> ???
         ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1911, offset 72452, length 4):
  - Location: `string_literal`
  - Hex context: `29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a`
  - Context: `...? ???? ??????_????(?: &??????, >>>????<<< : ???) -> ???
            ???...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1911, offset 72458, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `... ??????_????(?: &??????, ????: >>>???<<< ) -> ???
            ????? ??...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1911, offset 72466, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f`
  - Context: `...????(?: &??????, ????: ???) -> >>>???<<< ????? ???? ??????_???(?: &????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1912, offset 72483, length 5):
  - Location: `string_literal`
  - Hex context: `3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20`
  - Context: `...(?: &??????, ????: ???) -> ??? >>>?????<<< ???? ??????_???(?: &??????) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 1912, offset 72489, length 4):
  - Location: `string_literal`
  - Hex context: `28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???) -> ???
            ????? >>>????<<< ??????_???(?: &??????) -> ???...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 34** (line 1912, offset 72494, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...-> ???
            ????? ???? >>>??????<<< _???(?: &??????) -> ???

   ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1912, offset 72501, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????) -> ???

       ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 1912, offset 72509, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< ) -> ???

            ???? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 37** (line 1912, offset 72520, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f`
  - Context: `...???? ??????_???(?: &??????) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 1914, offset 72539, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `... ??????_???(?: &??????) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1914, offset 72544, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 1915, offset 72572, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(3)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 41** (line 1915, offset 72582, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(3)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 42** (line 1915, offset 72589, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (3)
                ??????_??...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 43** (line 1916, offset 72615, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(3) >>>??????<<< _???(?, 0, 10)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 44** (line 1916, offset 72622, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??(3)
                ??????_ >>>???<<< (?, 0, 10)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 45** (line 1917, offset 72653, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 0, 10) >>>??????<<< _???(?, 1, 20)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 46** (line 1917, offset 72660, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..., 10)
                ??????_ >>>???<<< (?, 1, 20)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1918, offset 72691, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 1, 20) >>>??????<<< _???(?, 2, 30)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 48** (line 1918, offset 72698, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..., 20)
                ??????_ >>>???<<< (?, 2, 30)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 49** (line 1919, offset 72729, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 2, 30) >>>?????<<< ?0 = ??????_????(?, 0)
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 50** (line 1919, offset 72740, length 6):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...0)
                ????? ?0 = >>>??????<<< _????(?, 0)
                ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 51** (line 1919, offset 72747, length 4):
  - Location: `string_literal`
  - Hex context: `5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 30`
  - Context: `...            ????? ?0 = ??????_ >>>????<<< (?, 0)
                ????? ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 52** (line 1920, offset 72775, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 30 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?0 = ??????_????(?, 0) >>>?????<<< ? = ??????_???(?)
           ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 53** (line 1920, offset 72785, length 6):
  - Location: `string_literal`
  - Hex context: `3f 30 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... 0)
                ????? ? = >>>??????<<< _???(?)
                ????(...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 54** (line 1920, offset 72792, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>???<<< (?)
                ????(?0)...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 55** (line 1921, offset 72816, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_???(?) >>>????<<< (?0)
                ????(?)...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 56** (line 1922, offset 72842, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...?(?)
                ????(?0) >>>????<<< (?)
            }
        "#...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 57** (line 1929, offset 73167, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 58** (line 1929, offset 73173, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 59** (line 1933, offset 73345, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 60** (line 1933, offset 73351, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 61** (line 1943, offset 73772, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 62** (line 1944, offset 73848, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 63** (line 1944, offset 73852, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 64** (line 1944, offset 73858, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `كامل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 65** (line 1953, offset 74160, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61`
  - Context: `...ontains("shahin_array_new"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 66** (line 1953, offset 74167, length 5):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6e 65 77 22 29`
  - Context: `...s("shahin_array_new"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_ne...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 67** (line 1953, offset 74176, length 3):
  - Location: `string_literal`
  - Hex context: `69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6e 65 77 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..._array_new"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_new");
 ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 68** (line 1953, offset 74180, length 7):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6e 65 77 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...ay_new"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_new");
        a...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 69** (line 1954, offset 74259, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61`
  - Context: `...ontains("shahin_array_set"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 70** (line 1954, offset 74266, length 5):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 73 65 74 22 29`
  - Context: `...s("shahin_array_set"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_se...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 71** (line 1954, offset 74275, length 3):
  - Location: `string_literal`
  - Hex context: `69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 73 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..._array_set"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_set");
 ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 72** (line 1954, offset 74279, length 7):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 73 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...ay_set"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_set");
        a...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 73** (line 1955, offset 74358, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61`
  - Context: `...ontains("shahin_array_get"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 74** (line 1955, offset 74365, length 5):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 67 65 74 22 29`
  - Context: `...s("shahin_array_get"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_ge...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 75** (line 1955, offset 74374, length 3):
  - Location: `string_literal`
  - Hex context: `69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 67 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..._array_get"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_get");
 ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 76** (line 1955, offset 74378, length 7):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 67 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...ay_get"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_get");
        a...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 77** (line 1956, offset 74460, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c`
  - Context: `...ains("shahin_array_length"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 78** (line 1956, offset 74467, length 5):
  - Location: `string_literal`
  - Hex context: `73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 22 29`
  - Context: `...shahin_array_length"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_le...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 79** (line 1956, offset 74476, length 3):
  - Location: `string_literal`
  - Hex context: `63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ray_length"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_length");...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 80** (line 1956, offset 74480, length 7):
  - Location: `string_literal`
  - Hex context: `61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...length"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_length");
    }...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_full_pipeline_multi_use (line 1905)

- Status: ANALYZED
- Total 0x3F bytes: 397
- Corrupted runs (3+): 80
- Confidence: H:3 M:30 L:47
- Repairability: Manual Required

  **Run 1** (line 1907, offset 72197, length 6):
  - Location: `comment`
  - Hex context: `65 73 74 5f 61 72 72 61 79 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20`
  - Context: `...line_multi_use() {
        // >>>??????<<< ?????? ?????? ???????? ???????...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1907, offset 72204, length 6):
  - Location: `comment`
  - Hex context: `61 79 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...lti_use() {
        // ?????? >>>??????<<< ?????? ???????? ???????? ??? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1907, offset 72211, length 6):
  - Location: `comment`
  - Hex context: `5f 70 69 70 65 6c 69 6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>??????<<< ???????? ???????? ??? ???? (MI...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1907, offset 72218, length 8):
  - Location: `comment`
  - Hex context: `6e 65 5f 6d 75 6c 74 69 5f 75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...       // ?????? ?????? ?????? >>>????????<<< ???????? ??? ???? (MIR+IR)
  ...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1907, offset 72227, length 8):
  - Location: `comment`
  - Hex context: `75 73 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `... ?????? ?????? ?????? ???????? >>>????????<<< ??? ???? (MIR+IR)
        let...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1907, offset 72236, length 3):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...????? ?????? ???????? ???????? >>>???<<< ???? (MIR+IR)
        let cod...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1907, offset 72240, length 4):
  - Location: `comment`
  - Hex context: `20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...? ?????? ???????? ???????? ??? >>>????<<< (MIR+IR)
        let code = r...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1909, offset 72291, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 28 4d 49 52 2b 49 52 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...IR+IR)
        let code = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1909, offset 72297, length 4):
  - Location: `string_literal`
  - Hex context: `49 52 2b 49 52 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... code = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1909, offset 72302, length 6):
  - Location: `string_literal`
  - Hex context: `29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1909, offset 72309, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1909, offset 72315, length 3):
  - Location: `string_literal`
  - Hex context: `74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1909, offset 72320, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1909, offset 72328, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1910, offset 72348, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????, ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1910, offset 72354, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????, ????: ?...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1910, offset 72359, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????, ????: ???, ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1910, offset 72366, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????, ????: ???, ????: ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1910, offset 72374, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< , ????: ???, ????: ???)
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1910, offset 72382, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a`
  - Context: `...?? ???? ??????_???(?: &??????, >>>????<<< : ???, ????: ???)
           ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1910, offset 72388, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `...? ??????_???(?: &??????, ????: >>>???<<< , ????: ???)
            ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1910, offset 72393, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f`
  - Context: `...???_???(?: &??????, ????: ???, >>>????<<< : ???)
            ????? ????...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1910, offset 72399, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f`
  - Context: `...?(?: &??????, ????: ???, ????: >>>???<<< )
            ????? ???? ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1911, offset 72417, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20`
  - Context: `...&??????, ????: ???, ????: ???) >>>?????<<< ???? ??????_????(?: &??????, ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1911, offset 72423, length 4):
  - Location: `string_literal`
  - Hex context: `26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ????: ???)
            ????? >>>????<<< ??????_????(?: &??????, ????: ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1911, offset 72428, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...: ???)
            ????? ???? >>>??????<<< _????(?: &??????, ????: ???) -...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1911, offset 72435, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>????<<< (?: &??????, ????: ???) -> ???...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1911, offset 72444, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...   ????? ???? ??????_????(?: & >>>??????<<< , ????: ???) -> ???
         ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1911, offset 72452, length 4):
  - Location: `string_literal`
  - Hex context: `29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a`
  - Context: `...? ???? ??????_????(?: &??????, >>>????<<< : ???) -> ???
            ???...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1911, offset 72458, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `... ??????_????(?: &??????, ????: >>>???<<< ) -> ???
            ????? ??...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1911, offset 72466, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f`
  - Context: `...????(?: &??????, ????: ???) -> >>>???<<< ????? ???? ??????_???(?: &????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1912, offset 72483, length 5):
  - Location: `string_literal`
  - Hex context: `3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20`
  - Context: `...(?: &??????, ????: ???) -> ??? >>>?????<<< ???? ??????_???(?: &??????) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 1912, offset 72489, length 4):
  - Location: `string_literal`
  - Hex context: `28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???) -> ???
            ????? >>>????<<< ??????_???(?: &??????) -> ???...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 34** (line 1912, offset 72494, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...-> ???
            ????? ???? >>>??????<<< _???(?: &??????) -> ???

   ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1912, offset 72501, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????) -> ???

       ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 1912, offset 72509, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< ) -> ???

            ???? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 37** (line 1912, offset 72520, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f`
  - Context: `...???? ??????_???(?: &??????) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 1914, offset 72539, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `... ??????_???(?: &??????) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1914, offset 72544, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 1915, offset 72572, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(3)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 41** (line 1915, offset 72582, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(3)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 42** (line 1915, offset 72589, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (3)
                ??????_??...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 43** (line 1916, offset 72615, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(3) >>>??????<<< _???(?, 0, 10)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 44** (line 1916, offset 72622, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??(3)
                ??????_ >>>???<<< (?, 0, 10)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 45** (line 1917, offset 72653, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 0, 10) >>>??????<<< _???(?, 1, 20)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 46** (line 1917, offset 72660, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..., 10)
                ??????_ >>>???<<< (?, 1, 20)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1918, offset 72691, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 1, 20) >>>??????<<< _???(?, 2, 30)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 48** (line 1918, offset 72698, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..., 20)
                ??????_ >>>???<<< (?, 2, 30)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 49** (line 1919, offset 72729, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 2, 30) >>>?????<<< ?0 = ??????_????(?, 0)
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 50** (line 1919, offset 72740, length 6):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...0)
                ????? ?0 = >>>??????<<< _????(?, 0)
                ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 51** (line 1919, offset 72747, length 4):
  - Location: `string_literal`
  - Hex context: `5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 30`
  - Context: `...            ????? ?0 = ??????_ >>>????<<< (?, 0)
                ????? ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 52** (line 1920, offset 72775, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 30 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?0 = ??????_????(?, 0) >>>?????<<< ? = ??????_???(?)
           ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 53** (line 1920, offset 72785, length 6):
  - Location: `string_literal`
  - Hex context: `3f 30 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... 0)
                ????? ? = >>>??????<<< _???(?)
                ????(...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 54** (line 1920, offset 72792, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>???<<< (?)
                ????(?0)...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 55** (line 1921, offset 72816, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_???(?) >>>????<<< (?0)
                ????(?)...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 56** (line 1922, offset 72842, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...?(?)
                ????(?0) >>>????<<< (?)
            }
        "#...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 57** (line 1929, offset 73167, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 58** (line 1929, offset 73173, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 59** (line 1933, offset 73345, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 60** (line 1933, offset 73351, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 61** (line 1943, offset 73772, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 62** (line 1944, offset 73848, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 63** (line 1944, offset 73852, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 64** (line 1944, offset 73858, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `كامل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 65** (line 1953, offset 74160, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61`
  - Context: `...ontains("shahin_array_new"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 66** (line 1953, offset 74167, length 5):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6e 65 77 22 29`
  - Context: `...s("shahin_array_new"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_ne...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 67** (line 1953, offset 74176, length 3):
  - Location: `string_literal`
  - Hex context: `69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6e 65 77 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..._array_new"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_new");
 ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 68** (line 1953, offset 74180, length 7):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6e 65 77 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...ay_new"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_new");
        a...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 69** (line 1954, offset 74259, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61`
  - Context: `...ontains("shahin_array_set"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 70** (line 1954, offset 74266, length 5):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 73 65 74 22 29`
  - Context: `...s("shahin_array_set"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_se...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 71** (line 1954, offset 74275, length 3):
  - Location: `string_literal`
  - Hex context: `69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 73 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..._array_set"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_set");
 ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 72** (line 1954, offset 74279, length 7):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 73 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...ay_set"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_set");
        a...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 73** (line 1955, offset 74358, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61`
  - Context: `...ontains("shahin_array_get"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 74** (line 1955, offset 74365, length 5):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 67 65 74 22 29`
  - Context: `...s("shahin_array_get"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_ge...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 75** (line 1955, offset 74374, length 3):
  - Location: `string_literal`
  - Hex context: `69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 67 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..._array_get"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_get");
 ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 76** (line 1955, offset 74378, length 7):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 67 65 74 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...ay_get"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_get");
        a...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 77** (line 1956, offset 74460, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c`
  - Context: `...ains("shahin_array_length"), " >>>???<<< ?? ????? IR ??? ??????? shahin...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 78** (line 1956, offset 74467, length 5):
  - Location: `string_literal`
  - Hex context: `73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 22 29`
  - Context: `...shahin_array_length"), "??? ?? >>>?????<<< IR ??? ??????? shahin_array_le...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 79** (line 1956, offset 74476, length 3):
  - Location: `string_literal`
  - Hex context: `63 6f 6e 74 61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ray_length"), "??? ?? ????? IR >>>???<<< ??????? shahin_array_length");...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 80** (line 1956, offset 74480, length 7):
  - Location: `string_literal`
  - Hex context: `61 69 6e 73 28 22 73 68 61 68 69 6e 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...length"), "??? ?? ????? IR ??? >>>???????<<< shahin_array_length");
    }...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_get_operations (line 1806)

- Status: ANALYZED
- Total 0x3F bytes: 164
- Corrupted runs (3+): 32
- Confidence: H:2 M:7 L:23
- Repairability: Manual Required

  **Run 1** (line 1808, offset 68877, length 6):
  - Location: `comment`
  - Hex context: `0a 20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20`
  - Context: `...get_operations() {
        // >>>??????<<< ????? ????? ????????
        ...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1808, offset 68884, length 5):
  - Location: `comment`
  - Hex context: `20 74 65 73 74 5f 61 72 72 61 79 5f 67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...rations() {
        // ?????? >>>?????<<< ????? ????????
        let so...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1808, offset 68890, length 5):
  - Location: `comment`
  - Hex context: `61 72 72 61 79 5f 67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...s() {
        // ?????? ????? >>>?????<<< ????????
        let source =...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1808, offset 68896, length 8):
  - Location: `comment`
  - Hex context: `67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...
        // ?????? ????? ????? >>>????????<<< let source = r#"
            ...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1810, offset 68944, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1810, offset 68950, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1810, offset 68955, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1810, offset 68962, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1810, offset 68968, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1810, offset 68973, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1810, offset 68981, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_????(?: &???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1811, offset 69001, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_????(?: &??????, ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1811, offset 69007, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_????(?: &??????, ????: ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1811, offset 69012, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _????(?: &??????, ????: ???) -...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1811, offset 69019, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>????<<< (?: &??????, ????: ???) -> ???...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1811, offset 69028, length 6):
  - Location: `string_literal`
  - Hex context: `2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...   ????? ???? ??????_????(?: & >>>??????<<< , ????: ???) -> ???

       ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1811, offset 69036, length 4):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a`
  - Context: `...? ???? ??????_????(?: &??????, >>>????<<< : ???) -> ???

            ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1811, offset 69042, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `... ??????_????(?: &??????, ????: >>>???<<< ) -> ???

            ???? ?...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1811, offset 69050, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f`
  - Context: `...????(?: &??????, ????: ???) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1813, offset 69069, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `...(?: &??????, ????: ???) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1813, offset 69074, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 22** (line 1814, offset 69102, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(1)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1814, offset 69112, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(1)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 1814, offset 69119, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (1)
                ????? ? =...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1815, offset 69145, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(1) >>>?????<<< ? = ??????_????(?, 0)
       ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1815, offset 69155, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...(1)
                ????? ? = >>>??????<<< _????(?, 0)
            }
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1815, offset 69162, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>????<<< (?, 0)
            }
       ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1819, offset 69272, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????? ????? ????????: {...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 1819, offset 69276, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????? ????? ????????: {:?}", r...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 30** (line 1819, offset 69283, length 5):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????<<< ????? ????????: {:?}", result....`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1819, offset 69289, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f`
  - Context: `...ult.is_ok(), "??? ?????? ????? >>>?????<<< ????????: {:?}", result.err())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1819, offset 69295, length 8):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `..._ok(), "??? ?????? ????? ????? >>>????????<<< : {:?}", result.err());
    }...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_length (line 1870)

- Status: ANALYZED
- Total 0x3F bytes: 155
- Corrupted runs (3+): 31
- Confidence: H:2 M:8 L:21
- Repairability: Manual Required

  **Run 1** (line 1872, offset 71056, length 6):
  - Location: `comment`
  - Hex context: `23 5b 74 65 73 74 5d 0d 0a 20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 28 29 20 7b 0d 0a 20`
  - Context: `...t_array_length() {
        // >>>??????<<< ?????? ??? ??? ????????
     ...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1872, offset 71063, length 6):
  - Location: `comment`
  - Hex context: `0d 0a 20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `..._length() {
        // ?????? >>>??????<<< ??? ??? ????????
        let ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1872, offset 71070, length 3):
  - Location: `comment`
  - Hex context: `6e 20 74 65 73 74 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>???<<< ??? ????????
        let sour...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1872, offset 71074, length 3):
  - Location: `comment`
  - Hex context: `73 74 5f 61 72 72 61 79 5f 6c 65 6e 67 74 68 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
        // ?????? ?????? ??? >>>???<<< ????????
        let source =...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1872, offset 71078, length 8):
  - Location: `comment`
  - Hex context: `72 72 61 79 5f 6c 65 6e 67 74 68 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...      // ?????? ?????? ??? ??? >>>????????<<< let source = r#"
            ...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1874, offset 71126, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1874, offset 71132, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1874, offset 71137, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1874, offset 71144, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1874, offset 71150, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1874, offset 71155, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1874, offset 71163, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1875, offset 71183, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1875, offset 71189, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????) -> ???...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 1875, offset 71194, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????) -> ???

   ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1875, offset 71201, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????) -> ???

       ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1875, offset 71209, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< ) -> ???

            ???? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1875, offset 71220, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f`
  - Context: `...???? ??????_???(?: &??????) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1877, offset 71239, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `... ??????_???(?: &??????) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1877, offset 71244, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1878, offset 71272, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(10)
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1878, offset 71282, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(10)
                ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1878, offset 71289, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (10)
                ????? ? ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1879, offset 71316, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(10) >>>?????<<< ? = ??????_???(?)
           ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1879, offset 71326, length 6):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...10)
                ????? ? = >>>??????<<< _???(?)
                ????(...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1879, offset 71333, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>???<<< (?)
                ????(?)
...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 1880, offset 71357, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_???(?) >>>????<<< (?)
            }
        "#...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1884, offset 71464, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ??? ????????: {:?}", re...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 1884, offset 71468, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ??? ????????: {:?}", result.er...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 30** (line 1884, offset 71475, length 3):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>???<<< ????????: {:?}", result.err())...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1884, offset 71479, length 8):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...esult.is_ok(), "??? ?????? ??? >>>????????<<< : {:?}", result.err());
    }...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_multiple_arrays (line 1887)

- Status: ANALYZED
- Total 0x3F bytes: 195
- Corrupted runs (3+): 36
- Confidence: H:2 M:10 L:24
- Repairability: Manual Required

  **Run 1** (line 1889, offset 71584, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 6d 75 6c 74 69 70 6c 65 5f 61 72 72 61 79 73 28 29 20 7b 0d 0a 20`
  - Context: `...ultiple_arrays() {
        // >>>??????<<< ????? ???????? ??????? ??????...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1889, offset 71591, length 5):
  - Location: `comment`
  - Hex context: `74 65 73 74 5f 61 72 72 61 79 5f 6d 75 6c 74 69 70 6c 65 5f 61 72 72 61 79 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `..._arrays() {
        // ?????? >>>?????<<< ???????? ??????? ??????
     ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1889, offset 71597, length 8):
  - Location: `comment`
  - Hex context: `72 72 61 79 5f 6d 75 6c 74 69 70 6c 65 5f 61 72 72 61 79 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...s() {
        // ?????? ????? >>>????????<<< ??????? ??????
        let so...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1889, offset 71606, length 7):
  - Location: `comment`
  - Hex context: `69 70 6c 65 5f 61 72 72 61 79 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...      // ?????? ????? ???????? >>>???????<<< ??????
        let source = r...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1889, offset 71614, length 6):
  - Location: `comment`
  - Hex context: `61 79 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `... ?????? ????? ???????? ??????? >>>??????<<< let source = r#"
            ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1891, offset 71660, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1891, offset 71666, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1891, offset 71671, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1891, offset 71678, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1891, offset 71684, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1891, offset 71689, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1891, offset 71697, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1892, offset 71717, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1892, offset 71723, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????) -> ???...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 1892, offset 71728, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????) -> ???

   ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1892, offset 71735, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????) -> ???

       ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1892, offset 71743, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< ) -> ???

            ???? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1892, offset 71754, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f`
  - Context: `...???? ??????_???(?: &??????) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1894, offset 71773, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `... ??????_???(?: &??????) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1894, offset 71778, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ?1...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1895, offset 71806, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ?1 = ??????_?????(5)
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1895, offset 71817, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... {
                ????? ?1 = >>>??????<<< _?????(5)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1895, offset 71824, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31`
  - Context: `...            ????? ?1 = ??????_ >>>?????<<< (5)
                ????? ?1 ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1896, offset 71850, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?1 = ??????_?????(5) >>>?????<<< ?1 = ??????_???(?1)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1896, offset 71861, length 6):
  - Location: `string_literal`
  - Hex context: `20 3f 31 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...5)
                ????? ?1 = >>>??????<<< _???(?1)
                ????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1896, offset 71868, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31`
  - Context: `...            ????? ?1 = ??????_ >>>???<<< (?1)
                ????? ?2...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 1897, offset 71893, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?1 = ??????_???(?1) >>>?????<<< ?2 = ??????_?????(10)
       ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1897, offset 71904, length 6):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 31 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...1)
                ????? ?2 = >>>??????<<< _?????(10)
                ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1897, offset 71911, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32`
  - Context: `...            ????? ?2 = ??????_ >>>?????<<< (10)
                ????? ?2...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 1898, offset 71938, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?2 = ??????_?????(10) >>>?????<<< ?2 = ??????_???(?2)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1898, offset 71949, length 6):
  - Location: `string_literal`
  - Hex context: `3f 32 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...0)
                ????? ?2 = >>>??????<<< _???(?2)
            }
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 32** (line 1898, offset 71956, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32`
  - Context: `...            ????? ?2 = ??????_ >>>???<<< (?2)
            }
        "...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 1902, offset 72063, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????????? ????????: {:?...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 1902, offset 72067, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????????? ????????: {:?}", res...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 35** (line 1902, offset 72074, length 9):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????????<<< ????????: {:?}", result.err())...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 1902, offset 72084, length 8):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...is_ok(), "??? ?????? ????????? >>>????????<<< : {:?}", result.err());
    }...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_set_get_operations (line 1784)

- Status: ANALYZED
- Total 0x3F bytes: 296
- Corrupted runs (3+): 58
- Confidence: H:3 M:15 L:40
- Repairability: Manual Required

  **Run 1** (line 1786, offset 68041, length 6):
  - Location: `comment`
  - Hex context: `20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 73 65 74 5f 67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20`
  - Context: `...get_operations() {
        // >>>??????<<< ????? ?????? ????? ???????? — ...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1786, offset 68048, length 5):
  - Location: `comment`
  - Hex context: `74 5f 61 72 72 61 79 5f 73 65 74 5f 67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...rations() {
        // ?????? >>>?????<<< ?????? ????? ???????? — ??????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1786, offset 68054, length 6):
  - Location: `comment`
  - Hex context: `79 5f 73 65 74 5f 67 65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...s() {
        // ?????? ????? >>>??????<<< ????? ???????? — ??????? ?????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1786, offset 68061, length 5):
  - Location: `comment`
  - Hex context: `65 74 5f 6f 70 65 72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...        // ?????? ????? ?????? >>>?????<<< ???????? — ??????? ???????? ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1786, offset 68067, length 8):
  - Location: `comment`
  - Hex context: `72 61 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...  // ?????? ????? ?????? ????? >>>????????<<< — ??????? ???????? ????? ??? ?...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1786, offset 68080, length 7):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...??? ?????? ????? ???????? — ?? >>>???????<<< ??????? ????? ??? ????
      ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1786, offset 68088, length 8):
  - Location: `comment`
  - Hex context: `2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 e2 80`
  - Context: `...?? ????? ???????? — ??????? ?? >>>????????<<< ???? ??? ????
        let sou...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1786, offset 68097, length 5):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...???????? — ??????? ???????? ?? >>>?????<<< ?? ????
        let source = ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1786, offset 68103, length 3):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...?? — ??????? ???????? ????? ?? >>>???<<< ???
        let source = r#"...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1786, offset 68107, length 4):
  - Location: `comment`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20`
  - Context: `... ??????? ???????? ????? ??? ?? >>>????<<< let source = r#"
            ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1788, offset 68151, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1788, offset 68157, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1788, offset 68162, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1788, offset 68169, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 1788, offset 68175, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1788, offset 68180, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1788, offset 68188, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1789, offset 68208, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????, ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1789, offset 68214, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????, ????: ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1789, offset 68219, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????, ????: ???, ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1789, offset 68226, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????, ????: ???, ????: ...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1789, offset 68234, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< , ????: ???, ????: ???)
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1789, offset 68242, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a`
  - Context: `...?? ???? ??????_???(?: &??????, >>>????<<< : ???, ????: ???)
           ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1789, offset 68248, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `...? ??????_???(?: &??????, ????: >>>???<<< , ????: ???)
            ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1789, offset 68253, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f`
  - Context: `...???_???(?: &??????, ????: ???, >>>????<<< : ???)
            ????? ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1789, offset 68259, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f`
  - Context: `...?(?: &??????, ????: ???, ????: >>>???<<< )
            ????? ???? ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 1790, offset 68277, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20`
  - Context: `...&??????, ????: ???, ????: ???) >>>?????<<< ???? ??????_????(?: &??????, ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1790, offset 68283, length 4):
  - Location: `string_literal`
  - Hex context: `26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ????: ???)
            ????? >>>????<<< ??????_????(?: &??????, ????: ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 1790, offset 68288, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...: ???)
            ????? ???? >>>??????<<< _????(?: &??????, ????: ???) -...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1790, offset 68295, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>????<<< (?: &??????, ????: ???) -> ???...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1790, offset 68304, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...   ????? ???? ??????_????(?: & >>>??????<<< , ????: ???) -> ???

       ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 32** (line 1790, offset 68312, length 4):
  - Location: `string_literal`
  - Hex context: `29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a`
  - Context: `...? ???? ??????_????(?: &??????, >>>????<<< : ???) -> ???

            ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 1790, offset 68318, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `... ??????_????(?: &??????, ????: >>>???<<< ) -> ???

            ???? ?...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 1790, offset 68326, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f`
  - Context: `...????(?: &??????, ????: ???) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 35** (line 1792, offset 68345, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `...(?: &??????, ????: ???) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 1792, offset 68350, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 37** (line 1793, offset 68378, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(3)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 1793, offset 68388, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(3)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1793, offset 68395, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (3)
                ??????_??...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 40** (line 1794, offset 68421, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(3) >>>??????<<< _???(?, 0, 10)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 41** (line 1794, offset 68428, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??(3)
                ??????_ >>>???<<< (?, 0, 10)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 42** (line 1795, offset 68459, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 0, 10) >>>??????<<< _???(?, 1, 20)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 43** (line 1795, offset 68466, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 30 2c 20 31 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..., 10)
                ??????_ >>>???<<< (?, 1, 20)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 44** (line 1796, offset 68497, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 1, 20) >>>??????<<< _???(?, 2, 30)
              ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 45** (line 1796, offset 68504, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 31 2c 20 32 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..., 20)
                ??????_ >>>???<<< (?, 2, 30)
                ??...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 46** (line 1797, offset 68535, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...??????_???(?, 2, 30) >>>?????<<< ?0 = ??????_????(?, 0)
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1797, offset 68546, length 6):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...0)
                ????? ?0 = >>>??????<<< _????(?, 0)
                ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 48** (line 1797, offset 68553, length 4):
  - Location: `string_literal`
  - Hex context: `5f 3f 3f 3f 28 3f 2c 20 32 2c 20 33 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 30`
  - Context: `...            ????? ?0 = ??????_ >>>????<<< (?, 0)
                ????? ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 49** (line 1798, offset 68581, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 30 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?0 = ??????_????(?, 0) >>>?????<<< ?1 = ??????_????(?, 1)
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 50** (line 1798, offset 68592, length 6):
  - Location: `string_literal`
  - Hex context: `30 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...0)
                ????? ?1 = >>>??????<<< _????(?, 1)
                ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 51** (line 1798, offset 68599, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 30 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31`
  - Context: `...            ????? ?1 = ??????_ >>>????<<< (?, 1)
                ????? ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 52** (line 1799, offset 68627, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 31 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?1 = ??????_????(?, 1) >>>?????<<< ?2 = ??????_????(?, 2)
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 53** (line 1799, offset 68638, length 6):
  - Location: `string_literal`
  - Hex context: `31 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...1)
                ????? ?2 = >>>??????<<< _????(?, 2)
            }
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 54** (line 1799, offset 68645, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32`
  - Context: `...            ????? ?2 = ??????_ >>>????<<< (?, 2)
            }
       ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 55** (line 1803, offset 68755, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ????????: {:?}",...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 56** (line 1803, offset 68759, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ????????: {:?}", result...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 57** (line 1803, offset 68766, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ????????: {:?}", result.err())...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 58** (line 1803, offset 68773, length 8):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...lt.is_ok(), "??? ?????? ?????? >>>????????<<< : {:?}", result.err());
    }...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_array_with_loop (line 1822)

- Status: ANALYZED
- Total 0x3F bytes: 258
- Corrupted runs (3+): 47
- Confidence: H:3 M:20 L:24
- Repairability: Manual Required

  **Run 1** (line 1824, offset 69394, length 6):
  - Location: `comment`
  - Hex context: `65 73 74 5d 0d 0a 20 20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 77 69 74 68 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20`
  - Context: `...rray_with_loop() {
        // >>>??????<<< ????????? ?? ????? ??????? — ?...`
  - Expected: `مصفوفة`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1824, offset 69401, length 9):
  - Location: `comment`
  - Hex context: `20 20 20 66 6e 20 74 65 73 74 5f 61 72 72 61 79 5f 77 69 74 68 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...th_loop() {
        // ?????? >>>?????????<<< ?? ????? ??????? — ??????? ???...`
  - Expected: `يحتوي_على`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1824, offset 69414, length 5):
  - Location: `comment`
  - Hex context: `72 61 79 5f 77 69 74 68 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...        // ?????? ????????? ?? >>>?????<<< ??????? — ??????? ???????? ???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1824, offset 69420, length 7):
  - Location: `comment`
  - Hex context: `74 68 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...  // ?????? ????????? ?? ????? >>>???????<<< — ??????? ???????? ????? ?? ??...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1824, offset 69432, length 7):
  - Location: `comment`
  - Hex context: `0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...???????? ?? ????? ??????? — ?? >>>???????<<< ??????? ????? ?? ??????
     ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1824, offset 69440, length 8):
  - Location: `comment`
  - Hex context: `20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 e2 80`
  - Context: `... ?? ????? ??????? — ??????? ?? >>>????????<<< ???? ?? ??????
        let so...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1824, offset 69449, length 5):
  - Location: `comment`
  - Hex context: `3f 20 3f 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `... ??????? — ??????? ???????? ?? >>>?????<<< ? ??????
        let source =...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1824, offset 69458, length 6):
  - Location: `comment`
  - Hex context: `3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...— ??????? ???????? ????? ?? ?? >>>??????<<< let source = r#"
            ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1826, offset 69504, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ???? ??????_?????(???: ???) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1826, offset 69510, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ource = r#"
            ????? >>>????<<< ??????_?????(???: ???) -> ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1826, offset 69515, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... = r#"
            ????? ???? >>>??????<<< _?????(???: ???) -> ??????
  ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1826, offset 69522, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>?????<<< (???: ???) -> ??????
        ...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1826, offset 69528, length 3):
  - Location: `string_literal`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...      ????? ???? ??????_?????( >>>???<<< : ???) -> ??????
            ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1826, offset 69533, length 3):
  - Location: `string_literal`
  - Hex context: `65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f`
  - Context: `...  ????? ???? ??????_?????(???: >>>???<<< ) -> ??????
            ?????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1826, offset 69541, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f`
  - Context: `...???? ??????_?????(???: ???) -> >>>??????<<< ????? ???? ??????_???(?: &????...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1827, offset 69561, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...????_?????(???: ???) -> ?????? >>>?????<<< ???? ??????_???(?: &??????, ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1827, offset 69567, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...) -> ??????
            ????? >>>????<<< ??????_???(?: &??????, ????: ?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1827, offset 69572, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...??????
            ????? ???? >>>??????<<< _???(?: &??????, ????: ???, ??...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1827, offset 69579, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3a 20 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????, ????: ???, ????: ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1827, offset 69587, length 6):
  - Location: `string_literal`
  - Hex context: `20 2d 3e 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< , ????: ???, ????: ???)
     ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1827, offset 69595, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a`
  - Context: `...?? ???? ??????_???(?: &??????, >>>????<<< : ???, ????: ???)
           ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1827, offset 69601, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f`
  - Context: `...? ??????_???(?: &??????, ????: >>>???<<< , ????: ???)
            ????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1827, offset 69606, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f`
  - Context: `...???_???(?: &??????, ????: ???, >>>????<<< : ???)
            ????? ????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1827, offset 69612, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f`
  - Context: `...?(?: &??????, ????: ???, ????: >>>???<<< )
            ????? ???? ????...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 25** (line 1828, offset 69630, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20`
  - Context: `...&??????, ????: ???, ????: ???) >>>?????<<< ???? ??????_???(?: &??????) ->...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1828, offset 69636, length 4):
  - Location: `string_literal`
  - Hex context: `26 3f 3f 3f 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ????: ???)
            ????? >>>????<<< ??????_???(?: &??????) -> ???...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 1828, offset 69641, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...: ???)
            ????? ???? >>>??????<<< _???(?: &??????) -> ???

   ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1828, offset 69648, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3a 20 3f 3f 3f 2c 20 3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...            ????? ???? ??????_ >>>???<<< (?: &??????) -> ???

       ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1828, offset 69656, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3a 20 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...    ????? ???? ??????_???(?: & >>>??????<<< ) -> ???

            ???? ?...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1828, offset 69667, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f`
  - Context: `...???? ??????_???(?: &??????) -> >>>???<<< ???? ??????() {
             ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 31** (line 1830, offset 69686, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20`
  - Context: `... ??????_???(?: &??????) -> ??? >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1830, offset 69691, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 3a 20 26 3f 3f 3f 3f 3f 3f 29 20 2d 3e 20 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20`
  - Context: `...??) -> ???

            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 33** (line 1831, offset 69719, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...

            ???? ??????() { >>>?????<<< ? = ??????_?????(5)
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 1831, offset 69729, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>??????<<< _?????(5)
                ???...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1831, offset 69736, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>?????<<< (5)
                ????? ? =...`
  - Expected: `وظيفة`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 1832, offset 69762, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 28 35 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_?????(5) >>>?????<<< ? = 0
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 37** (line 1833, offset 69791, length 5):
  - Location: `string_literal`
  - Hex context: `28 35 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...)
                ????? ? = 0 >>>?????<<< ? < 5 {
                    ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 1834, offset 69826, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3c 20 35 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????? ? < 5 { >>>??????<<< _???(?, ?, ? * 10)
          ...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1834, offset 69833, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3c 20 35 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...{
                    ??????_ >>>???<<< (?, ?, ? * 10)
              ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 1837, offset 69918, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...? = ? + 1
                } >>>?????<<< ? = ??????_???(?)
           ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 41** (line 1837, offset 69928, length 6):
  - Location: `string_literal`
  - Hex context: `2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...  }
                ????? ? = >>>??????<<< _???(?)
                ????(...`
  - Expected: `مصفوفة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 42** (line 1837, offset 69935, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>???<<< (?)
                ????(?)
...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 43** (line 1838, offset 69959, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_???(?) >>>????<<< (?)
            }
        "#...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 44** (line 1842, offset 70066, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????????? ?? ???????: {...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 45** (line 1842, offset 70070, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????????? ?? ???????: {:?}", r...`
  - Expected: `مصفوفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 46** (line 1842, offset 70077, length 9):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????????<<< ?? ???????: {:?}", result.err(...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1842, offset 70090, length 7):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...ok(), "??? ?????? ????????? ?? >>>???????<<< : {:?}", result.err());
    }...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_c_for_break_continue (line 1176)

- Status: ANALYZED
- Total 0x3F bytes: 75
- Corrupted runs (3+): 13
- Confidence: H:0 M:5 L:8
- Repairability: Manual Required

  **Run 1** (line 1179, offset 47165, length 4):
  - Location: `string_literal`
  - Hex context: `6b 5f 63 6f 6e 74 69 6e 75 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...inue() {
        let code = " >>>????<<< ??????() {
                ??...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 1179, offset 47170, length 6):
  - Location: `string_literal`
  - Hex context: `74 69 6e 75 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1180, offset 47198, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = 0
                ?? (???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1181, offset 47231, length 5):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?? ? = 0
                ?? ( >>>?????<<< ? = 1; ? < 10; ? = ? + 1) {...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1182, offset 47286, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 20 3d 20 31 3b 20 3f 20 3c 20 31 30 3b 20 3f 20 3d 20 3f 20 2b 20 31 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? = 1; ? < 10; ? = ? + 1) { >>>???<<< ? == 5 {
                    ...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1183, offset 47324, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3d 3d 20 35 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? == 5 { >>>????<<< }
                    ??? ?...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1185, offset 47373, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????
                    } >>>???<<< ? == 8 {
                    ...`
  - Expected: `لكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1186, offset 47411, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3d 3d 20 38 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? == 8 { >>>????<<< }
                    ? = ?...`
  - Expected: `اكسر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1196, offset 47805, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1196, offset 47811, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1200, offset 47983, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1200, offset 47989, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1210, offset 48400, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_c_for_loop_full_pipeline (line 1135)

- Status: ANALYZED
- Total 0x3F bytes: 90
- Corrupted runs (3+): 16
- Confidence: H:5 M:3 L:8
- Repairability: Manual Required

  **Run 1** (line 1138, offset 45593, length 4):
  - Location: `string_literal`
  - Hex context: `6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...line() {
        let code = " >>>????<<< ??????() {
                ??...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 1138, offset 45598, length 6):
  - Location: `string_literal`
  - Hex context: `65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1139, offset 45626, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = 0
                ?? (???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1140, offset 45659, length 5):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?? ? = 0
                ?? ( >>>?????<<< ? = 1; ? < 5; ? = ? + 1) {
  ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1149, offset 46058, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1149, offset 46064, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1153, offset 46236, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1153, offset 46242, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 9** (line 1163, offset 46663, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1164, offset 46739, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 1164, offset 46743, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1164, offset 46749, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `كامل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 1173, offset 47036, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73`
  - Context: `...sert!(ir.contains("switch"), " >>>???<<< ?? ????? ??? switch ??????");...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 1173, offset 47043, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29`
  - Context: `...ir.contains("switch"), "??? ?? >>>?????<<< ??? switch ??????");
    }
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 1173, offset 47049, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f`
  - Context: `...tains("switch"), "??? ?? ????? >>>???<<< switch ??????");
    }

   ...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 1173, offset 47060, length 6):
  - Location: `string_literal`
  - Hex context: `21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...ch"), "??? ?? ????? ??? switch >>>??????<<< ");
    }

    #[test]
   ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_c_for_no_init (line 1213)

- Status: ANALYZED
- Total 0x3F bytes: 53
- Corrupted runs (3+): 8
- Confidence: H:0 M:0 L:8
- Repairability: Manual Required

  **Run 1** (line 1216, offset 48519, length 4):
  - Location: `string_literal`
  - Hex context: `6f 72 5f 6e 6f 5f 69 6e 69 74 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...init() {
        let code = " >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1216, offset 48524, length 6):
  - Location: `string_literal`
  - Hex context: `5f 69 6e 69 74 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1217, offset 48552, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = 0
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1218, offset 48581, length 5):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 0 >>>?????<<< ? = 1
                ?? (; ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1228, offset 49002, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1228, offset 49008, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1232, offset 49180, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1232, offset 49186, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_basic_check (line 1356)

- Status: ANALYZED
- Total 0x3F bytes: 277
- Corrupted runs (3+): 52
- Confidence: H:2 M:40 L:10
- Repairability: Manual Required

  **Run 1** (line 1358, offset 54279, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 66 6e 20 74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 62 61 73 69 63 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20`
  - Context: `...or_basic_check() {
        // >>>??????<<< ?????? ??? ????? ?? ???? ?????...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1358, offset 54286, length 6):
  - Location: `comment`
  - Hex context: `65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 62 61 73 69 63 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...c_check() {
        // ?????? >>>??????<<< ??? ????? ?? ???? ?????? ?????...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1358, offset 54293, length 3):
  - Location: `comment`
  - Hex context: `63 75 6c 61 74 6f 72 5f 62 61 73 69 63 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>???<<< ????? ?? ???? ?????? ??????
 ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1358, offset 54297, length 5):
  - Location: `comment`
  - Hex context: `74 6f 72 5f 62 61 73 69 63 5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
        // ?????? ?????? ??? >>>?????<<< ?? ???? ?????? ??????
       ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1358, offset 54306, length 4):
  - Location: `comment`
  - Hex context: `5f 63 68 65 63 6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `... // ?????? ?????? ??? ????? ?? >>>????<<< ?????? ??????
        let sou...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1358, offset 54311, length 6):
  - Location: `comment`
  - Hex context: `6b 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...????? ?????? ??? ????? ?? ???? >>>??????<<< ??????
        let source = r...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1358, offset 54318, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f`
  - Context: `...????? ??? ????? ?? ???? ?????? >>>??????<<< let source = r#"
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1360, offset 54364, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1360, offset 54369, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1361, offset 54398, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1363, offset 54437, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1363, offset 54442, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1364, offset 54471, length 4):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? - ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1366, offset 54510, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2d 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? - ?
            } >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1366, offset 54515, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2d 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1367, offset 54544, length 4):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? * ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1369, offset 54583, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? * ?
            } >>>????<<< ????(?, ?) {
                ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1369, offset 54588, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>????<<< (?, ?) {
                ????...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1370, offset 54618, length 4):
  - Location: `string_literal`
  - Hex context: `7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ????(?, ?) { >>>????<<< ? / ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1372, offset 54657, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2f 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? / ?
            } >>>????<<< ????_??????(?, ?) {
         ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1372, offset 54662, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2f 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>????<<< _??????(?, ?) {
             ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 22** (line 1372, offset 54667, length 6):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 20 3f 20 2f 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...     }
            ???? ????_ >>>??????<<< (?, ?) {
                ????...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1373, offset 54699, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ????_??????(?, ?) { >>>????<<< ? % ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 1375, offset 54738, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 25 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? % ?
            } >>>????<<< ??????() {
                ??...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 25** (line 1375, offset 54743, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 25 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????("??...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1376, offset 54771, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>????<<< ("??? ????? ?????")
         ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1376, offset 54777, length 3):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??() {
                ????(" >>>???<<< ????? ?????")
               ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1376, offset 54781, length 5):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????("??? >>>?????<<< ?????")
                ?????...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1376, offset 54787, length 5):
  - Location: `other`
  - Hex context: `20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 22`
  - Context: `...               ????("??? ????? >>>?????<<< ")
                ????? ? = ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1377, offset 54812, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 22 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????("??? ????? ?????") >>>?????<<< ? = 10
                ????? ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 31** (line 1378, offset 54842, length 5):
  - Location: `string_literal`
  - Hex context: `22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20 20 20 20 20`
  - Context: `...
                ????? ? = 10 >>>?????<<< ? = 5
                ????? ?...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 32** (line 1379, offset 54871, length 5):
  - Location: `string_literal`
  - Hex context: `20 31 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20`
  - Context: `...0
                ????? ? = 5 >>>?????<<< ?1 = ???(?, ?)
              ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 33** (line 1379, offset 54882, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... 5
                ????? ?1 = >>>???<<< (?, ?)
                ????(?...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 34** (line 1380, offset 54909, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?1 = ???(?, ?) >>>????<<< (?1)
                ????? ?2...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1381, offset 54935, length 5):
  - Location: `string_literal`
  - Hex context: `28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20`
  - Context: `..., ?)
                ????(?1) >>>?????<<< ?2 = ???(?, ?)
              ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 36** (line 1381, offset 54946, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...1)
                ????? ?2 = >>>???<<< (?, ?)
                ????(?...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 37** (line 1382, offset 54973, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 3f 3f 3f 28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?2 = ???(?, ?) >>>????<<< (?2)
                ????? ?3...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 38** (line 1383, offset 54999, length 5):
  - Location: `string_literal`
  - Hex context: `28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 32 29 0d 0a 20 20 20 20 20 20`
  - Context: `..., ?)
                ????(?2) >>>?????<<< ?3 = ???(?, ?)
              ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 39** (line 1383, offset 55010, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 32 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...2)
                ????? ?3 = >>>???<<< (?, ?)
                ????(?...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 1384, offset 55037, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 33 20 3d 20 3f 3f 3f 28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?3 = ???(?, ?) >>>????<<< (?3)
                ????? ?4...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 41** (line 1385, offset 55063, length 5):
  - Location: `string_literal`
  - Hex context: `28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `..., ?)
                ????(?3) >>>?????<<< ?4 = ????(?, ?)
             ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 42** (line 1385, offset 55074, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...3)
                ????? ?4 = >>>????<<< (?, ?)
                ????(?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 43** (line 1386, offset 55102, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 34 20 3d 20 3f 3f 3f 3f 28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?4 = ????(?, ?) >>>????<<< (?4)
                ????? ?5...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 44** (line 1387, offset 55128, length 5):
  - Location: `string_literal`
  - Hex context: `28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 34 29 0d 0a 20 20 20 20 20 20`
  - Context: `..., ?)
                ????(?4) >>>?????<<< ?5 = ????_??????(?, ?)
      ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 45** (line 1387, offset 55139, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 34 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...4)
                ????? ?5 = >>>????<<< _??????(?, ?)
               ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 46** (line 1387, offset 55144, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 34 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20`
  - Context: `...              ????? ?5 = ????_ >>>??????<<< (?, ?)
                ????(?...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1388, offset 55174, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 35 20 3d 20 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?5 = ????_??????(?, ?) >>>????<<< (?5)
            }
        "...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 48** (line 1392, offset 55282, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????? ??????? ???????: ...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 49** (line 1392, offset 55286, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????? ??????? ???????: {:?}", ...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 50** (line 1392, offset 55293, length 5):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????<<< ??????? ???????: {:?}", result...`
  - Expected: `أساسي`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 51** (line 1392, offset 55299, length 7):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f`
  - Context: `...ult.is_ok(), "??? ?????? ????? >>>???????<<< ???????: {:?}", result.err());...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 52** (line 1392, offset 55307, length 7):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...k(), "??? ?????? ????? ??????? >>>???????<<< : {:?}", result.err());
    }...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_complex_expressions (line 1425)

- Status: ANALYZED
- Total 0x3F bytes: 158
- Corrupted runs (3+): 30
- Confidence: H:1 M:21 L:8
- Repairability: Manual Required

  **Run 1** (line 1427, offset 56292, length 6):
  - Location: `comment`
  - Hex context: `73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 63 6f 6d 70 6c 65 78 5f 65 78 70 72 65 73 73 69 6f 6e 73 28 29 20 7b 0d 0a 20`
  - Context: `...ex_expressions() {
        // >>>??????<<< ?????? ????? ?????????? ??????...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1427, offset 56299, length 6):
  - Location: `comment`
  - Hex context: `75 6c 61 74 6f 72 5f 63 6f 6d 70 6c 65 78 5f 65 78 70 72 65 73 73 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...essions() {
        // ?????? >>>??????<<< ????? ?????????? ???????
    ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1427, offset 56306, length 5):
  - Location: `comment`
  - Hex context: `63 6f 6d 70 6c 65 78 5f 65 78 70 72 65 73 73 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>?????<<< ?????????? ???????
        le...`
  - Expected: `تعبير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1427, offset 56312, length 10):
  - Location: `comment`
  - Hex context: `78 5f 65 78 70 72 65 73 73 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...        // ?????? ?????? ????? >>>??????????<<< ???????
        let source = ...`
  - Expected: `?`
  - Confidence: 0.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1427, offset 56323, length 7):
  - Location: `comment`
  - Hex context: `6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...?????? ?????? ????? ?????????? >>>???????<<< let source = r#"
            ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1429, offset 56370, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1429, offset 56375, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1430, offset 56404, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1432, offset 56443, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1432, offset 56448, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1433, offset 56477, length 4):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? * ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1435, offset 56516, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? * ?
            } >>>????<<< ??????() {
                ??...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1435, offset 56521, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ?1...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1436, offset 56549, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ?1 = ???(???(1, 2), 3)
      ...`
  - Expected: `تعبير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1436, offset 56560, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... {
                ????? ?1 = >>>???<<< (???(1, 2), 3)
              ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1436, offset 56564, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f`
  - Context: `...               ????? ?1 = ???( >>>???<<< (1, 2), 3)
                ??...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1437, offset 56595, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 28 3f 3f 3f 28 31 2c 20 32 29 2c 20 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?1 = ???(???(1, 2), 3) >>>????<<< (?1)
                ????? ?2...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1438, offset 56621, length 5):
  - Location: `string_literal`
  - Hex context: `32 29 2c 20 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20`
  - Context: `..., 3)
                ????(?1) >>>?????<<< ?2 = ???(???(2, 3), ???(4, 1))...`
  - Expected: `تعبير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1438, offset 56632, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...1)
                ????? ?2 = >>>???<<< (???(2, 3), ???(4, 1))
      ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1438, offset 56636, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f`
  - Context: `...               ????? ?2 = ???( >>>???<<< (2, 3), ???(4, 1))
          ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1438, offset 56647, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 28 3f 31 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 3f 3f 3f 28 3f`
  - Context: `...     ????? ?2 = ???(???(2, 3), >>>???<<< (4, 1))
                ????(...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 22** (line 1439, offset 56675, length 4):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 32 20 3d 20 3f 3f 3f 28 3f 3f 3f 28 32 2c 20 33 29 2c 20 3f 3f 3f 28 34 2c 20 31 29 29 0d 0a 20 20 20 20 20 20`
  - Context: `...?2 = ???(???(2, 3), ???(4, 1)) >>>????<<< (?2)
                ????? ?3...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1440, offset 56701, length 5):
  - Location: `string_literal`
  - Hex context: `34 2c 20 31 29 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 32 29 0d 0a 20 20 20 20 20 20`
  - Context: `... 1))
                ????(?2) >>>?????<<< ?3 = (1 + 2) * (3 + 4)
      ...`
  - Expected: `تعبير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 1441, offset 56747, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 33 20 3d 20 28 31 20 2b 20 32 29 20 2a 20 28 33 20 2b 20 34 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ?3 = (1 + 2) * (3 + 4) >>>????<<< (?3)
                ????? ?4...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 25** (line 1442, offset 56773, length 5):
  - Location: `string_literal`
  - Hex context: `33 20 2b 20 34 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...+ 4)
                ????(?3) >>>?????<<< ?4 = (((10 + 2) * 3) - 4) / 2...`
  - Expected: `تعبير`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1443, offset 56826, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 34 20 3d 20 28 28 28 31 30 20 2b 20 32 29 20 2a 20 33 29 20 2d 20 34 29 20 2f 20 32 0d 0a 20 20 20 20 20 20`
  - Context: `... ?4 = (((10 + 2) * 3) - 4) / 2 >>>????<<< (?4)
            }
        "...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1447, offset 56934, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ???????? ???????: {:?}"...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 28** (line 1447, offset 56938, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ???????? ???????: {:?}", resul...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 1447, offset 56945, length 8):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>????????<<< ???????: {:?}", result.err());...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 1447, offset 56954, length 7):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `....is_ok(), "??? ?????? ???????? >>>???????<<< : {:?}", result.err());
    }...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_full_pipeline (line 1517)

- Status: ANALYZED
- Total 0x3F bytes: 168
- Corrupted runs (3+): 33
- Confidence: H:5 M:16 L:12
- Repairability: Manual Required

  **Run 1** (line 1519, offset 59078, length 6):
  - Location: `comment`
  - Hex context: `20 66 6e 20 74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20`
  - Context: `..._full_pipeline() {
        // >>>??????<<< ?????? ?????? (MIR + IR) ?????...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1519, offset 59085, length 6):
  - Location: `comment`
  - Hex context: `74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ipeline() {
        // ?????? >>>??????<<< ?????? (MIR + IR) ????? ??????...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1519, offset 59092, length 6):
  - Location: `comment`
  - Hex context: `6c 61 74 6f 72 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>??????<<< (MIR + IR) ????? ???????
    ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1519, offset 59110, length 5):
  - Location: `comment`
  - Hex context: `65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 28`
  - Context: `...????? ?????? ?????? (MIR + IR) >>>?????<<< ???????
        let code = r#...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1519, offset 59116, length 7):
  - Location: `comment`
  - Hex context: `0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 28 4d 49 52 20 2b 20`
  - Context: `...?????? ?????? (MIR + IR) ????? >>>???????<<< let code = r#"
            ??...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1521, offset 59161, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...??????
        let code = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1521, offset 59166, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...t code = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1522, offset 59195, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1524, offset 59234, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>????<<< ??????() {
                ??...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1524, offset 59239, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1525, offset 59267, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ? = 5
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1526, offset 59296, length 5):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 5 >>>?????<<< ? = 3
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1527, offset 59325, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 33 0d 0a 20 20 20 20 20 20`
  - Context: `...5
                ????? ? = 3 >>>?????<<< ? = ???(?, ?)
               ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1527, offset 59335, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 33 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...= 3
                ????? ? = >>>???<<< (?, ?)
                ????(?...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1528, offset 59362, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 28 3f 2c 20 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ???(?, ?) >>>????<<< (?)
            }
        "#...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1535, offset 59687, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1535, offset 59693, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1539, offset 59865, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1539, offset 59871, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 20** (line 1549, offset 60292, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1550, offset 60367, length 3):
  - Location: `string_literal`
  - Hex context: `6f 72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e`
  - Context: `...t!(mir_functions.len() >= 2, " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 22** (line 1550, offset 60374, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32`
  - Context: `..._functions.len() >= 2, "??? ?? >>>?????<<< ??? ????? ?????? (?????? + ???...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1550, offset 60380, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f`
  - Context: `...ions.len() >= 2, "??? ?? ????? >>>???<<< ????? ?????? (?????? + ???): {...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 24** (line 1550, offset 60384, length 5):
  - Location: `string_literal`
  - Hex context: `73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `....len() >= 2, "??? ?? ????? ??? >>>?????<<< ?????? (?????? + ???): {}", mi...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1550, offset 60390, length 6):
  - Location: `string_literal`
  - Hex context: `6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `... >= 2, "??? ?? ????? ??? ????? >>>??????<<< (?????? + ???): {}", mir_funct...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1550, offset 60398, length 6):
  - Location: `string_literal`
  - Hex context: `74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + ???): {}", mir_functions.len...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1550, offset 60407, length 3):
  - Location: `string_literal`
  - Hex context: `28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...??? ??? ????? ?????? (?????? + >>>???<<< ): {}", mir_functions.len());...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1559, offset 60709, length 3):
  - Location: `string_literal`
  - Hex context: `74 79 70 65 73 2c 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63`
  - Context: `...        assert!(ir.contains("@ >>>???<<< ") || ir.contains("@shahin_"),...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 29** (line 1559, offset 60744, length 3):
  - Location: `string_literal`
  - Hex context: `28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 3f 3f 3f 22 29 20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68`
  - Context: `... || ir.contains("@shahin_"), " >>>???<<< ?? ????? IR ??? ???? ???");
 ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1559, offset 60751, length 5):
  - Location: `string_literal`
  - Hex context: `74 61 69 6e 73 28 22 40 3f 3f 3f 22 29 20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29`
  - Context: `....contains("@shahin_"), "??? ?? >>>?????<<< IR ??? ???? ???");
    }

 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1559, offset 60760, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 22 29 20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...("@shahin_"), "??? ?? ????? IR >>>???<<< ???? ???");
    }

    #[te...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 32** (line 1559, offset 60764, length 4):
  - Location: `string_literal`
  - Hex context: `20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...hahin_"), "??? ?? ????? IR ??? >>>????<<< ???");
    }

    #[test]
...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 33** (line 1559, offset 60769, length 3):
  - Location: `string_literal`
  - Hex context: `72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 49 52`
  - Context: `..._"), "??? ?? ????? IR ??? ???? >>>???<<< ");
    }

    #[test]
   ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_calculator_function_chaining (line 1500)

- Status: ANALYZED
- Total 0x3F bytes: 97
- Corrupted runs (3+): 19
- Confidence: H:14 M:0 L:5
- Repairability: Manual Required

  **Run 1** (line 1502, offset 58599, length 6):
  - Location: `comment`
  - Hex context: `74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 66 75 6e 63 74 69 6f 6e 5f 63 68 61 69 6e 69 6e 67 28 29 20 7b 0d 0a 20`
  - Context: `...ction_chaining() {
        // >>>??????<<< ????? ????????? ??????
      ...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1502, offset 58606, length 5):
  - Location: `comment`
  - Hex context: `6c 63 75 6c 61 74 6f 72 5f 66 75 6e 63 74 69 6f 6e 5f 63 68 61 69 6e 69 6e 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...haining() {
        // ?????? >>>?????<<< ????????? ??????
        let ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 3** (line 1502, offset 58612, length 9):
  - Location: `comment`
  - Hex context: `6f 72 5f 66 75 6e 63 74 69 6f 6e 5f 63 68 61 69 6e 69 6e 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...g() {
        // ?????? ????? >>>?????????<<< ??????
        let source = r...`
  - Expected: `يحتوي_على`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1502, offset 58622, length 6):
  - Location: `comment`
  - Hex context: `6e 5f 63 68 61 69 6e 69 6e 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...     // ?????? ????? ????????? >>>??????<<< let source = r#"
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1504, offset 58668, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 6** (line 1504, offset 58673, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 1505, offset 58702, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 1507, offset 58741, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 9** (line 1507, offset 58746, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 1508, offset 58775, length 4):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? * ?
            }
        ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 1510, offset 58814, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? * ?
            } >>>?????<<< ? = ???(???(2, 3), ???(4, 5))...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1510, offset 58824, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
            ????? ? = >>>???<<< (???(2, 3), ???(4, 5))
      ...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 1510, offset 58828, length 3):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f`
  - Context: `... }
            ????? ? = ???( >>>???<<< (2, 3), ???(4, 5))
          ...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 1510, offset 58839, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 28 3f`
  - Context: `...      ????? ? = ???(???(2, 3), >>>???<<< (4, 5))
            ????(?)
...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 1511, offset 58863, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 28 3f 3f 3f 28 32 2c 20 33 29 2c 20 3f 3f 3f 28 34 2c 20 35 29 29 0d 0a 20 20`
  - Context: `... ? = ???(???(2, 3), ???(4, 5)) >>>????<<< (?)
        "#;
        let ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 1514, offset 58955, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ????? ??????: {:?}", re...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 1514, offset 58959, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ????? ??????: {:?}", result.er...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1514, offset 58966, length 5):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>?????<<< ??????: {:?}", result.err());...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 1514, offset 58972, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f`
  - Context: `...ult.is_ok(), "??? ?????? ????? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_multiple_calls (line 1485)

- Status: ANALYZED
- Total 0x3F bytes: 110
- Corrupted runs (3+): 21
- Confidence: H:1 M:10 L:10
- Repairability: Manual Required

  **Run 1** (line 1487, offset 58132, length 6):
  - Location: `comment`
  - Hex context: `66 6e 20 74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 6d 75 6c 74 69 70 6c 65 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20`
  - Context: `...multiple_calls() {
        // >>>??????<<< ??????? ??? ?????? ??? ???? ??...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1487, offset 58139, length 7):
  - Location: `comment`
  - Hex context: `5f 63 61 6c 63 75 6c 61 74 6f 72 5f 6d 75 6c 74 69 70 6c 65 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...e_calls() {
        // ?????? >>>???????<<< ??? ?????? ??? ???? ???? ?????...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1487, offset 58147, length 3):
  - Location: `comment`
  - Hex context: `74 6f 72 5f 6d 75 6c 74 69 70 6c 65 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `...) {
        // ?????? ??????? >>>???<<< ?????? ??? ???? ???? ??????
 ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1487, offset 58151, length 6):
  - Location: `comment`
  - Hex context: `6d 75 6c 74 69 70 6c 65 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...
        // ?????? ??????? ??? >>>??????<<< ??? ???? ???? ??????
        ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1487, offset 58158, length 3):
  - Location: `comment`
  - Hex context: `65 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...  // ?????? ??????? ??? ?????? >>>???<<< ???? ???? ??????
        let ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1487, offset 58162, length 4):
  - Location: `comment`
  - Hex context: `6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f`
  - Context: `... ?????? ??????? ??? ?????? ??? >>>????<<< ???? ??????
        let sourc...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1487, offset 58167, length 4):
  - Location: `comment`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...?? ??????? ??? ?????? ??? ???? >>>????<<< ??????
        let source = r...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1487, offset 58172, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20`
  - Context: `...????? ??? ?????? ??? ???? ???? >>>??????<<< let source = r#"
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1489, offset 58218, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1489, offset 58223, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1490, offset 58252, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1492, offset 58291, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>?????<<< ?1 = ???(1, 2)
            ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1492, offset 58302, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...     }
            ????? ?1 = >>>???<<< (1, 2)
            ????? ?2 =...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1493, offset 58325, length 5):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 28 31 2c 20 32 29 0d 0a 20 20`
  - Context: `...          ????? ?1 = ???(1, 2) >>>?????<<< ?2 = ???(3, 4)
            ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 1493, offset 58336, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 3f 28 31 2c 20 32 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...(1, 2)
            ????? ?2 = >>>???<<< (3, 4)
            ????? ?3 =...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1494, offset 58359, length 5):
  - Location: `string_literal`
  - Hex context: `32 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 3f 3f 3f 28 33 2c 20 34 29 0d 0a 20 20`
  - Context: `...          ????? ?2 = ???(3, 4) >>>?????<<< ?3 = ???(5, 6)
        "#;
 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1494, offset 58370, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 3f 3f 3f 28 33 2c 20 34 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...(3, 4)
            ????? ?3 = >>>???<<< (5, 6)
        "#;
        l...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1497, offset 58464, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ??????????? ????????: {...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 1497, offset 58468, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ??????????? ????????: {:?}", r...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1497, offset 58475, length 11):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>???????????<<< ????????: {:?}", result.err())...`
  - Expected: `?`
  - Confidence: 0.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1497, offset 58487, length 8):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `..._ok(), "??? ?????? ??????????? >>>????????<<< : {:?}", result.err());
    }...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_nested_functions (line 1471)

- Status: ANALYZED
- Total 0x3F bytes: 112
- Corrupted runs (3+): 20
- Confidence: H:16 M:0 L:4
- Repairability: Manual Required

  **Run 1** (line 1473, offset 57700, length 6):
  - Location: `comment`
  - Hex context: `20 74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 6e 65 73 74 65 64 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20`
  - Context: `...sted_functions() {
        // >>>??????<<< ???? ??????? ?? ????? ??????? ...`
  - Expected: `متداخل`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1473, offset 57707, length 4):
  - Location: `comment`
  - Hex context: `61 6c 63 75 6c 61 74 6f 72 5f 6e 65 73 74 65 64 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...nctions() {
        // ?????? >>>????<<< ??????? ?? ????? ??????? (????...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 3** (line 1473, offset 57712, length 7):
  - Location: `comment`
  - Hex context: `61 74 6f 72 5f 6e 65 73 74 65 64 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f`
  - Context: `...ns() {
        // ?????? ???? >>>???????<<< ?? ????? ??????? (??????? ????...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1473, offset 57723, length 5):
  - Location: `comment`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f`
  - Context: `...     // ?????? ???? ??????? ?? >>>?????<<< ??????? (??????? ???? ???? ???...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 5** (line 1473, offset 57729, length 7):
  - Location: `comment`
  - Hex context: `69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `.../ ?????? ???? ??????? ?? ????? >>>???????<<< (??????? ???? ???? ????)
    ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1473, offset 57738, length 7):
  - Location: `comment`
  - Hex context: `0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...??? ??????? ?? ????? ??????? ( >>>???????<<< ???? ???? ????)
        let s...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1473, offset 57746, length 4):
  - Location: `comment`
  - Hex context: `20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...???? ?? ????? ??????? (??????? >>>????<<< ???? ????)
        let source...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 1473, offset 57751, length 4):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 28 3f 3f 3f`
  - Context: `...?? ????? ??????? (??????? ???? >>>????<<< ????)
        let source = r#...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 9** (line 1473, offset 57756, length 4):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 28 3f 3f 3f 3f 3f 3f 3f 20`
  - Context: `...??? ??????? (??????? ???? ???? >>>????<<< )
        let source = r#"
 ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 1475, offset 57801, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...???)
        let source = r#" >>>????<<< ?????(?) {
                ??...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 1475, offset 57806, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>?????<<< (?) {
                ???? ? ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1476, offset 57834, length 4):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 28 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ?????(?) { >>>????<<< ? * ?
            }
        ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 1478, offset 57873, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? * ?
            } >>>?????<<< ? = ?????(?????(2))
         ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 1478, offset 57883, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 20 3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
            ????? ? = >>>?????<<< (?????(2))
            ????(?...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 1478, offset 57889, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 2a 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20`
  - Context: `...
            ????? ? = ?????( >>>?????<<< (2))
            ????(?)
   ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 1479, offset 57912, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 28 3f 3f 3f 3f 3f 28 32 29 29 0d 0a 20 20`
  - Context: `...????? ? = ?????(?????(2)) >>>????<<< (?)
        "#;
        let ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 1482, offset 58004, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ?????????: {:?}"...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 18** (line 1482, offset 58008, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ?????????: {:?}", resul...`
  - Expected: `متداخل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 1482, offset 58015, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ?????????: {:?}", result.err()...`
  - Expected: `متداخل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 20** (line 1482, offset 58022, length 9):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...lt.is_ok(), "??? ?????? ?????? >>>?????????<<< : {:?}", result.err());
    }...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_structs (line 1450)

- Status: ANALYZED
- Total 0x3F bytes: 169
- Corrupted runs (3+): 32
- Confidence: H:2 M:22 L:8
- Repairability: Manual Required

  **Run 1** (line 1452, offset 57055, length 6):
  - Location: `comment`
  - Hex context: `5d 0d 0a 20 20 20 20 66 6e 20 74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 73 74 72 75 63 74 73 28 29 20 7b 0d 0a 20`
  - Context: `...ulator_structs() {
        // >>>??????<<< ??????? ??????? ?? ????? ?????...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1452, offset 57062, length 7):
  - Location: `comment`
  - Hex context: `66 6e 20 74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 73 74 72 75 63 74 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...structs() {
        // ?????? >>>???????<<< ??????? ?? ????? ???????
    ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1452, offset 57070, length 7):
  - Location: `comment`
  - Hex context: `63 61 6c 63 75 6c 61 74 6f 72 5f 73 74 72 75 63 74 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `...) {
        // ?????? ??????? >>>???????<<< ?? ????? ???????
        let ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1452, offset 57081, length 5):
  - Location: `comment`
  - Hex context: `73 74 72 75 63 74 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...  // ?????? ??????? ??????? ?? >>>?????<<< ???????
        let source = ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1452, offset 57087, length 7):
  - Location: `comment`
  - Hex context: `73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...????? ??????? ??????? ?? ????? >>>???????<<< let source = r#"
            ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1454, offset 57134, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ????? {
                ????:...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1454, offset 57139, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>?????<<< {
                ????: ???
...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1455, offset 57164, length 4):
  - Location: `string_literal`
  - Hex context: `20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `... r#"
            ???? ????? { >>>????<<< : ???
                ????: ?...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1455, offset 57170, length 3):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????? {
                ????: >>>???<<< ????: ???
            }...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1456, offset 57191, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20`
  - Context: `...? {
                ????: ??? >>>????<<< : ???
            }
        ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1456, offset 57197, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??: ???
                ????: >>>???<<< }
            ???? ????_??_??...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1458, offset 57229, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...????: ???
            } >>>????<<< ????_??_????(?, ?) {
        ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1458, offset 57234, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>????<<< _??_????(?, ?) {
            ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1458, offset 57242, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f`
  - Context: `...  }
            ???? ????_??_ >>>????<<< (?, ?) {
                ????...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1459, offset 57272, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 5f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ????_??_????(?, ?) { >>>????<<< ????? { ????: ? / ?, ????: ? %...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1459, offset 57277, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 5f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...(?, ?) {
                ???? >>>?????<<< { ????: ? / ?, ????: ? % ? }
...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1459, offset 57285, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 5f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f`
  - Context: `...
                ???? ????? { >>>????<<< : ? / ?, ????: ? % ? }
      ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1459, offset 57298, length 4):
  - Location: `string_literal`
  - Hex context: `2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 7b 20 3f 3f 3f`
  - Context: `...     ???? ????? { ????: ? / ?, >>>????<<< : ? % ? }
            }
    ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1461, offset 57340, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 20 2f 20 3f 2c 20 3f 3f 3f 3f 3a 20 3f 20 25 20 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `..., ????: ? % ? }
            } >>>????<<< ??????() {
                ??...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1461, offset 57345, length 6):
  - Location: `string_literal`
  - Hex context: `3f 2c 20 3f 3f 3f 3f 3a 20 3f 20 25 20 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1462, offset 57373, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ? = ????_??_????(10, 3)
     ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 22** (line 1462, offset 57383, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                ????? ? = >>>????<<< _??_????(10, 3)
             ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 1462, offset 57391, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20`
  - Context: `...            ????? ? = ????_??_ >>>????<<< (10, 3)
                ????(...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 1463, offset 57420, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 5f 3f 3f 5f 3f 3f 3f 3f 28 31 30 2c 20 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ????_??_????(10, 3) >>>????<<< (?.????)
                ????...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 25** (line 1463, offset 57427, length 4):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 20 3d 20 3f 3f 3f 3f 5f 3f 3f 5f 3f 3f 3f 3f 28 31 30 2c 20 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...0, 3)
                ????(?. >>>????<<< )
                ????(?.????...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1464, offset 57450, length 4):
  - Location: `string_literal`
  - Hex context: `33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 2e 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...
                ????(?.????) >>>????<<< (?.????)
            }
     ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1464, offset 57457, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 2e 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????)
                ????(?. >>>????<<< )
            }
        "#;...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1468, offset 57562, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ??????? ?? ????? ??????...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 29** (line 1468, offset 57566, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ??????? ?? ????? ???????: {:?}...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 1468, offset 57573, length 7):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>???????<<< ?? ????? ???????: {:?}", resul...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1468, offset 57584, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...s_ok(), "??? ?????? ??????? ?? >>>?????<<< ???????: {:?}", result.err());...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 32** (line 1468, offset 57590, length 7):
  - Location: `string_literal`
  - Hex context: `65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `..., "??? ?????? ??????? ?? ????? >>>???????<<< : {:?}", result.err());
    }...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_calculator_with_control_flow (line 1395)

- Status: ANALYZED
- Total 0x3F bytes: 173
- Corrupted runs (3+): 33
- Confidence: H:1 M:17 L:15
- Repairability: Manual Required

  **Run 1** (line 1397, offset 55418, length 6):
  - Location: `comment`
  - Hex context: `74 65 73 74 5f 63 61 6c 63 75 6c 61 74 6f 72 5f 77 69 74 68 5f 63 6f 6e 74 72 6f 6c 5f 66 6c 6f 77 28 29 20 7b 0d 0a 20`
  - Context: `...h_control_flow() {
        // >>>??????<<< ??? ????? ?? ???? ?? ?????? (?...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1397, offset 55425, length 3):
  - Location: `comment`
  - Hex context: `6c 63 75 6c 61 74 6f 72 5f 77 69 74 68 5f 63 6f 6e 74 72 6f 6c 5f 66 6c 6f 77 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ol_flow() {
        // ?????? >>>???<<< ????? ?? ???? ?? ?????? (???? ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1397, offset 55429, length 5):
  - Location: `comment`
  - Hex context: `61 74 6f 72 5f 77 69 74 68 5f 63 6f 6e 74 72 6f 6c 5f 66 6c 6f 77 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f`
  - Context: `...low() {
        // ?????? ??? >>>?????<<< ?? ???? ?? ?????? (???? ?????)...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1397, offset 55438, length 4):
  - Location: `comment`
  - Hex context: `5f 63 6f 6e 74 72 6f 6c 5f 66 6c 6f 77 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...        // ?????? ??? ????? ?? >>>????<<< ?? ?????? (???? ?????)
      ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1397, offset 55446, length 6):
  - Location: `comment`
  - Hex context: `5f 66 6c 6f 77 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...// ?????? ??? ????? ?? ???? ?? >>>??????<<< (???? ?????)
        let sour...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1397, offset 55454, length 4):
  - Location: `comment`
  - Hex context: `7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 3f`
  - Context: `... ??? ????? ?? ???? ?? ?????? ( >>>????<<< ?????)
        let source = r...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1397, offset 55459, length 5):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `... ????? ?? ???? ?? ?????? (???? >>>?????<<< )
        let source = r#"
 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1399, offset 55505, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...???)
        let source = r#" >>>????<<< ??????_???????(?) {
         ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1399, offset 55510, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>??????<<< _???????(?) {
               ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1399, offset 55517, length 7):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `... r#"
            ???? ??????_ >>>???????<<< (?) {
                ??? ? <...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1400, offset 55547, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 3f 28 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ??????_???????(?) { >>>???<<< ? < 0 {
                    ?...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1401, offset 55580, length 4):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3c 20 30 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? < 0 { >>>????<<< 0 - ?
                } ???? ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1402, offset 55610, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 30 20 2d 20 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???? 0 - ?
                } >>>????<<< {
                    ???? ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1403, offset 55638, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?
                } ???? { >>>????<<< ?
                }
        ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1406, offset 55692, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...              }
            } >>>????<<< ??????() {
                ??...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1406, offset 55697, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1407, offset 55725, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ? = 0
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1408, offset 55754, length 5):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 0 >>>?????<<< ? < 5 {
                    ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1409, offset 55789, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3c 20 35 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????? ? < 5 { >>>????<<< (?)
                    ? = ?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1412, offset 55864, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...? = ? + 1
                } >>>?????<<< ? = ??????_???????(-3)
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1412, offset 55874, length 6):
  - Location: `string_literal`
  - Hex context: `2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...  }
                ????? ? = >>>??????<<< _???????(-3)
                ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1412, offset 55881, length 7):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...             ????? ? = ??????_ >>>???????<<< (-3)
                ????(?)...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1413, offset 55910, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 3f 28 2d 33 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = ??????_???????(-3) >>>????<<< (?)
                ??? ? == ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 1414, offset 55935, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 28 2d 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20`
  - Context: `...?(-3)
                ????(?) >>>???<<< ? == 3 {
                    ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 25** (line 1415, offset 55969, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3d 3d 20 33 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? == 3 { >>>????<<< ("????")
                } ??...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 1415, offset 55975, length 4):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3d 3d 20 33 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>????<<< ")
                } ???? {...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 1416, offset 56001, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???("????")
                } >>>????<<< {
                    ????("?...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 1417, offset 56029, length 4):
  - Location: `string_literal`
  - Hex context: `22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...")
                } ???? { >>>????<<< ("???")
                }
  ...`
  - Expected: `عشري`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1417, offset 56035, length 3):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>???<<< ")
                }
       ...`
  - Expected: `عدد`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1422, offset 56159, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ?? ??????: {:?}"...`
  - Expected: `عدد`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 31** (line 1422, offset 56163, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ?? ??????: {:?}", resul...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1422, offset 56170, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ?? ??????: {:?}", result.err()...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 1422, offset 56180, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...is_ok(), "??? ?????? ?????? ?? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_closure_with_function_calls (line 1581)

- Status: ANALYZED
- Total 0x3F bytes: 90
- Corrupted runs (3+): 16
- Confidence: H:11 M:0 L:5
- Repairability: Manual Required

  **Run 1** (line 1583, offset 61393, length 6):
  - Location: `comment`
  - Hex context: `20 74 65 73 74 5f 63 6c 6f 73 75 72 65 5f 77 69 74 68 5f 66 75 6e 63 74 69 6f 6e 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20`
  - Context: `...function_calls() {
        // >>>??????<<< closures ?? ??????? ????
    ...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1583, offset 61412, length 7):
  - Location: `comment`
  - Hex context: `66 75 6e 63 74 69 6f 6e 5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 63 6c`
  - Context: `...
        // ?????? closures ?? >>>???????<<< ????
        let source = r#"...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1583, offset 61420, length 4):
  - Location: `comment`
  - Hex context: `5f 63 61 6c 6c 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 73 20 3f`
  - Context: `... // ?????? closures ?? ??????? >>>????<<< let source = r#"
            ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 4** (line 1585, offset 61464, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 5** (line 1585, offset 61469, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 6** (line 1586, offset 61498, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 1588, offset 61537, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 1588, offset 61542, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1589, offset 61570, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ? = 5
                ????? ?...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 1590, offset 61599, length 5):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 5 >>>?????<<< ? = || { ???(?, 3) }
        ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 1590, offset 61614, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f`
  - Context: `...                ????? ? = || { >>>???<<< (?, 3) }
                ????...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1591, offset 61643, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 3f 3f 28 3f 2c 20 33 29 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = || { ???(?, 3) } >>>?????<<< ? = ?()
                ????(...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 1592, offset 61674, length 4):
  - Location: `string_literal`
  - Hex context: `7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 28 29 0d 0a 20 20 20 20 20 20`
  - Context: `...
                ????? ? = ?() >>>????<<< (?)
            }
        "#...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 1596, offset 61781, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? closures ?? ??????: {:?...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 1596, offset 61785, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< closures ?? ??????: {:?}", res...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1596, offset 61804, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 63 6c`
  - Context: `..._ok(), "??? ?????? closures ?? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_comprehensive_full_pipeline (line 1236)

- Status: ANALYZED
- Total 0x3F bytes: 400
- Corrupted runs (3+): 72
- Confidence: H:9 M:17 L:46
- Repairability: Manual Required

  **Run 1** (line 1238, offset 49362, length 3):
  - Location: `comment`
  - Hex context: `20 74 65 73 74 5f 63 6f 6d 70 72 65 68 65 6e 73 69 76 65 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20`
  - Context: `..._full_pipeline() {
        // >>>???<<< ???????? ??? ??? ?????? ??????...`
  - Expected: `عام`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1238, offset 49366, length 8):
  - Location: `comment`
  - Hex context: `74 5f 63 6f 6d 70 72 65 68 65 6e 73 69 76 65 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20`
  - Context: `...l_pipeline() {
        // ??? >>>????????<<< ??? ??? ?????? ??????: ?? ? ??...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1238, offset 49375, length 3):
  - Location: `comment`
  - Hex context: `65 6e 73 69 76 65 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...e() {
        // ??? ???????? >>>???<<< ??? ?????? ??????: ?? ? ????? ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1238, offset 49379, length 3):
  - Location: `comment`
  - Hex context: `76 65 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 20 3f 3f 3f`
  - Context: `...{
        // ??? ???????? ??? >>>???<<< ?????? ??????: ?? ? ????? ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1238, offset 49383, length 6):
  - Location: `comment`
  - Hex context: `75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...       // ??? ???????? ??? ??? >>>??????<<< ??????: ?? ? ????? ???? ? ????...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1238, offset 49390, length 6):
  - Location: `comment`
  - Hex context: `65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f`
  - Context: `...// ??? ???????? ??? ??? ?????? >>>??????<<< : ?? ? ????? ???? ? ????? ????...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1238, offset 49403, length 5):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 2f 2f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...?? ??? ??? ?????? ??????: ?? ? >>>?????<<< ???? ? ????? ????? ? MIR ? IR...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1238, offset 49409, length 4):
  - Location: `comment`
  - Hex context: `2f 2f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3a 20 3f`
  - Context: `... ??? ?????? ??????: ?? ? ????? >>>????<<< ? ????? ????? ? MIR ? IR
    ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1238, offset 49416, length 5):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3a 20 3f 3f 20 3f 20 3f 3f 3f`
  - Context: `...???? ??????: ?? ? ????? ???? ? >>>?????<<< ????? ? MIR ? IR
        // ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1238, offset 49422, length 5):
  - Location: `comment`
  - Hex context: `3f 3f 20 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3a 20 3f 3f 20 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...?????: ?? ? ????? ???? ? ????? >>>?????<<< ? MIR ? IR
        // ?????? ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1239, offset 49451, length 6):
  - Location: `comment`
  - Hex context: `3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 20 4d 49 52 20 3f 20 49 52 0d 0a 20`
  - Context: `...? ????? ? MIR ? IR
        // >>>??????<<< ??????? ???? ???? ???? ???? ??...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1239, offset 49458, length 7):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 20 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 20 4d 49 52 20 3f 20 49 52 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `... ? MIR ? IR
        // ?????? >>>???????<<< ???? ???? ???? ???? ?? ?????? ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1239, offset 49466, length 4):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 20 4d 49 52 20 3f 20 49 52 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `... IR
        // ?????? ??????? >>>????<<< ???? ???? ???? ?? ?????? ?????...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1239, offset 49471, length 4):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 20 4d 49 52 20 3f 20 49 52 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...        // ?????? ??????? ???? >>>????<<< ???? ???? ?? ?????? ??????

...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1239, offset 49476, length 4):
  - Location: `comment`
  - Hex context: `3f 20 3f 20 4d 49 52 20 3f 20 49 52 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20`
  - Context: `...   // ?????? ??????? ???? ???? >>>????<<< ???? ?? ?????? ??????

     ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1239, offset 49481, length 4):
  - Location: `comment`
  - Hex context: `49 52 20 3f 20 49 52 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20`
  - Context: `... ?????? ??????? ???? ???? ???? >>>????<<< ?? ?????? ??????

        //...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1239, offset 49489, length 6):
  - Location: `comment`
  - Hex context: `0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...??????? ???? ???? ???? ???? ?? >>>??????<<< ??????

        // ?????? 1:...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1239, offset 49496, length 6):
  - Location: `comment`
  - Hex context: `20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20`
  - Context: `... ???? ???? ???? ???? ?? ?????? >>>??????<<< // ?????? 1: ??????? ??????? ?...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1241, offset 49517, length 6):
  - Location: `comment`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 0d 0a 20`
  - Context: `...?? ?????? ??????

        // >>>??????<<< 1: ??????? ??????? ????? ? MIR...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 20** (line 1241, offset 49527, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20`
  - Context: `...??????

        // ?????? 1: >>>???????<<< ??????? ????? ? MIR + IR
    ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1241, offset 49535, length 7):
  - Location: `comment`
  - Hex context: `20 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 31`
  - Context: `...
        // ?????? 1: ??????? >>>???????<<< ????? ? MIR + IR
        let ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1241, offset 49543, length 5):
  - Location: `comment`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 31 3a 20 3f 3f 3f 3f 3f 3f`
  - Context: `...  // ?????? 1: ??????? ??????? >>>?????<<< ? MIR + IR
        let code1 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1243, offset 49596, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 4d 49 52 20 2b 20 49 52 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 31 20 3d 20 22 0d 0a 20 20`
  - Context: `...IR + IR
        let code1 = " >>>?????<<< ? = 10
            ????? ? = ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1244, offset 49622, length 5):
  - Location: `string_literal`
  - Hex context: `20 63 6f 64 65 31 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20`
  - Context: `... = "
            ????? ? = 10 >>>?????<<< ? = ? + 5
        ";
       ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 1250, offset 49940, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ????? 1: {:?}", parser.errors(...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1250, offset 49946, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< 1: {:?}", parser.errors());
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 1254, offset 50120, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ?????? 1: {:?}", analyzer.erro...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1254, offset 50126, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< 1: {:?}", analyzer.errors());...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 29** (line 1264, offset 50550, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR 1: {:?}", mir_errors);
  ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 1265, offset 50628, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        /...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 1265, offset 50632, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        // ????...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1265, offset 50638, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        // ?????? 2:...`
  - Expected: `شامل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 33** (line 1267, offset 50664, length 6):
  - Location: `comment`
  - Hex context: `2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 4d 49 52 22 29 3b 0d 0a 0d 0a 20`
  - Context: `...???? ???? MIR");

        // >>>??????<<< 2: closures ?? ?????? Borrow ?...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 34** (line 1267, offset 50686, length 6):
  - Location: `comment`
  - Hex context: `3f 20 3f 3f 3f 3f 20 4d 49 52 22 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 32 3a 20 63 6c`
  - Context: `...      // ?????? 2: closures ?? >>>??????<<< Borrow ? MIR + IR
        let...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1269, offset 50747, length 5):
  - Location: `string_literal`
  - Hex context: `6f 77 20 3f 20 4d 49 52 20 2b 20 49 52 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 32 20 3d 20 22 0d 0a 20 20`
  - Context: `...IR + IR
        let code2 = " >>>?????<<< ? = 5
            ????? ? = |...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 1270, offset 50772, length 5):
  - Location: `string_literal`
  - Hex context: `74 20 63 6f 64 65 32 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...2 = "
            ????? ? = 5 >>>?????<<< ? = || { ? + 1 }
            ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 37** (line 1271, offset 50808, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ? = || { ? + 1 } >>>?????<<< result = ?()
        ";
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 1277, offset 51129, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ????? 2: {:?}", parser.errors(...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 39** (line 1277, offset 51135, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< 2: {:?}", parser.errors());
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 40** (line 1281, offset 51309, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ?????? 2: {:?}", analyzer.erro...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 41** (line 1281, offset 51315, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< 2: {:?}", analyzer.errors());...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 42** (line 1291, offset 51739, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR 2: {:?}", mir_errors);
  ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 43** (line 1294, offset 51843, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20`
  - Context: `...ons.len() >= 2,
            " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 44** (line 1294, offset 51850, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...n() >= 2,
            "??? ?? >>>?????<<< ??? ????? ?????? (?????? + clo...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 45** (line 1294, offset 51856, length 3):
  - Location: `string_literal`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 2,
            "??? ?? ????? >>>???<<< ????? ?????? (?????? + closure...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 46** (line 1294, offset 51860, length 5):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...
            "??? ?? ????? ??? >>>?????<<< ?????? (?????? + closure): {}"...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 1294, offset 51866, length 6):
  - Location: `string_literal`
  - Hex context: `2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< (?????? + closure): {}",
    ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 48** (line 1294, offset 51874, length 6):
  - Location: `string_literal`
  - Hex context: `3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + closure): {}",
            ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 49** (line 1298, offset 51957, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20`
  - Context: `...en()
        );

        // >>>??????<<< 3: move closure ? MIR + IR
  ...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 50** (line 1300, offset 52027, length 5):
  - Location: `string_literal`
  - Hex context: `72 65 20 3f 20 4d 49 52 20 2b 20 49 52 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 33 20 3d 20 22 0d 0a 20 20`
  - Context: `...IR + IR
        let code3 = " >>>?????<<< ? = 5
            ????? ? = ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 51** (line 1301, offset 52052, length 5):
  - Location: `string_literal`
  - Hex context: `74 20 63 6f 64 65 33 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...3 = "
            ????? ? = 5 >>>?????<<< ? = ??? || { ? + 1 }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 52** (line 1301, offset 52062, length 3):
  - Location: `string_literal`
  - Hex context: `22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? ? = 5
            ????? ? = >>>???<<< || { ? + 1 }
            ????...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 53** (line 1302, offset 52092, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ? = ??? || { ? + 1 } >>>?????<<< result = ?()
        ";
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 54** (line 1308, offset 52413, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ????? 3: {:?}", parser.errors(...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 55** (line 1308, offset 52419, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< 3: {:?}", parser.errors());
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 56** (line 1323, offset 52963, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20`
  - Context: `...ons.len() >= 2,
            " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 57** (line 1323, offset 52970, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...n() >= 2,
            "??? ?? >>>?????<<< ??? ????? ?????? (?????? + clo...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 58** (line 1323, offset 52976, length 3):
  - Location: `string_literal`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 2,
            "??? ?? ????? >>>???<<< ????? ?????? (?????? + closure...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 59** (line 1323, offset 52980, length 5):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...
            "??? ?? ????? ??? >>>?????<<< ?????? (?????? + closure): {}"...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 60** (line 1323, offset 52986, length 6):
  - Location: `string_literal`
  - Hex context: `2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< (?????? + closure): {}",
    ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 61** (line 1323, offset 52994, length 6):
  - Location: `string_literal`
  - Hex context: `3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + closure): {}",
            ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 62** (line 1327, offset 53077, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20`
  - Context: `...en()
        );

        // >>>??????<<< 4: ???? ????? ? MIR + IR
    ...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 63** (line 1327, offset 53087, length 4):
  - Location: `comment`
  - Hex context: `6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20`
  - Context: `...    );

        // ?????? 4: >>>????<<< ????? ? MIR + IR
        let ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 64** (line 1327, offset 53092, length 5):
  - Location: `comment`
  - Hex context: `6e 73 2e 6c 65 6e 28 29 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `...;

        // ?????? 4: ???? >>>?????<<< ? MIR + IR
        let code4 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 65** (line 1329, offset 53145, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 4d 49 52 20 2b 20 49 52 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 34 20 3d 20 22 0d 0a 20 20`
  - Context: `...IR + IR
        let code4 = " >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 66** (line 1329, offset 53150, length 3):
  - Location: `string_literal`
  - Hex context: `4d 49 52 20 2b 20 49 52 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 34 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...et code4 = "
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `عمل`
  - Confidence: 65.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 67** (line 1330, offset 53179, length 4):
  - Location: `string_literal`
  - Hex context: `20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 68** (line 1337, offset 53507, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ????? 4: {:?}", parser.errors(...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 69** (line 1337, offset 53513, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< 4: {:?}", parser.errors());
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 70** (line 1341, offset 53687, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ?????? 4: {:?}", analyzer.erro...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 71** (line 1341, offset 53693, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< 4: {:?}", analyzer.errors());...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 72** (line 1351, offset 54118, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR 4: {:?}", mir_errors);
  ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_comprehensive_self_hosting_readiness (line 951)

- Status: ANALYZED
- Total 0x3F bytes: 930
- Corrupted runs (3+): 169
- Confidence: H:11 M:56 L:102
- Repairability: Manual Required

  **Run 1** (line 953, offset 39382, length 7):
  - Location: `comment`
  - Hex context: `69 76 65 5f 73 65 6c 66 5f 68 6f 73 74 69 6e 67 5f 72 65 61 64 69 6e 65 73 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...adiness() {
        // ====== >>>???????<<< 1: ????????? — ???????? ??????...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 953, offset 39393, length 9):
  - Location: `comment`
  - Hex context: `73 74 69 6e 67 5f 72 65 61 64 69 6e 65 73 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 1: >>>?????????<<< — ???????? ??????? ????? =====...`
  - Expected: `يحتوي_على`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 953, offset 39407, length 8):
  - Location: `comment`
  - Hex context: `73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 31 3a 20 3f 3f 3f 3f`
  - Context: `...==== ??????? 1: ????????? — ?? >>>????????<<< ?????? ????? ======
        l...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 953, offset 39416, length 7):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 31 3a 20 3f 3f 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94`
  - Context: `...??? 1: ????????? — ???????? ?? >>>???????<<< ???? ======
        let level...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 953, offset 39424, length 5):
  - Location: `comment`
  - Hex context: `20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 31 3a 20 3f 3f 3f 3f 3f 3f 3f 3f 3f 20 e2 80 94 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...???????? — ???????? ??????? ?? >>>?????<<< =====
        let level1 = r#...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 955, offset 39476, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 31 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level1 = r#" >>>?????<<< ???_???? = 42
            ???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 955, offset 39482, length 3):
  - Location: `string_literal`
  - Hex context: `3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 31 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...evel1 = r#"
            ????? >>>???<<< _???? = 42
            ????? ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 955, offset 39486, length 4):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 31 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... = r#"
            ????? ???_ >>>????<<< = 42
            ????? ???_??...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 956, offset 39509, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 20 3d 20 34 32 0d 0a 20 20`
  - Context: `...           ????? ???_???? = 42 >>>?????<<< ???_???? = -10
            ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 956, offset 39515, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 20 3d 20 34 32 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...?_???? = 42
            ????? >>>???<<< _???? = -10
            ?????...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 956, offset 39519, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 20 3d 20 34 32 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? = 42
            ????? ???_ >>>????<<< = -10
            ????? ?? = ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 957, offset 39543, length 5):
  - Location: `string_literal`
  - Hex context: `34 32 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 20 3d 20 2d 31 30 0d 0a 20 20`
  - Context: `...          ????? ???_???? = -10 >>>?????<<< ?? = "?????"
            ????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 957, offset 39555, length 5):
  - Location: `other`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 20 3d 20 2d 31 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `... -10
            ????? ?? = " >>>?????<<< "
            ????? ????? = ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 958, offset 39575, length 5):
  - Location: `string_literal`
  - Hex context: `20 2d 31 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20`
  - Context: `...            ????? ?? = "?????" >>>?????<<< ????? = ????
            ????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 958, offset 39581, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...? = "?????"
            ????? >>>?????<<< = ????
            ????? ??? ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 958, offset 39589, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f`
  - Context: `...??"
            ????? ????? = >>>????<<< ????? ??? = ???
            ?...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 959, offset 39607, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 0d 0a 20 20`
  - Context: `...            ????? ????? = ???? >>>?????<<< ??? = ???
            ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 959, offset 39613, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???? = ????
            ????? >>>???<<< = ???
            ????? ??? =...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 959, offset 39619, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `... ????
            ????? ??? = >>>???<<< ????? ??? = 5 + 3
           ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 960, offset 39636, length 5):
  - Location: `string_literal`
  - Hex context: `20 3d 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 3f 3f 3f 0d 0a 20 20`
  - Context: `...?
            ????? ??? = ??? >>>?????<<< ??? = 5 + 3
            ?????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 960, offset 39642, length 3):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...? ??? = ???
            ????? >>>???<<< = 5 + 3
            ????? ???...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 22** (line 961, offset 39667, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 35 20 2b 20 33 0d 0a 20 20`
  - Context: `...
            ????? ??? = 5 + 3 >>>?????<<< ??? = 10 - 4
            ????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 961, offset 39673, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 35 20 2b 20 33 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...??? = 5 + 3
            ????? >>>???<<< = 10 - 4
            ????? ??...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 962, offset 39699, length 5):
  - Location: `string_literal`
  - Hex context: `20 2b 20 33 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 31 30 20 2d 20 34 0d 0a 20 20`
  - Context: `...            ????? ??? = 10 - 4 >>>?????<<< ??? = 6 * 7
            ?????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 962, offset 39705, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 31 30 20 2d 20 34 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...?? = 10 - 4
            ????? >>>???<<< = 6 * 7
            ????? ???...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 963, offset 39730, length 5):
  - Location: `string_literal`
  - Hex context: `30 20 2d 20 34 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 36 20 2a 20 37 0d 0a 20 20`
  - Context: `...
            ????? ??? = 6 * 7 >>>?????<<< ???? = 20 / 4
            ???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 963, offset 39736, length 4):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3d 20 36 20 2a 20 37 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...??? = 6 * 7
            ????? >>>????<<< = 20 / 4
            ????? ??...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 964, offset 39763, length 5):
  - Location: `string_literal`
  - Hex context: `2a 20 37 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 32 30 20 2f 20 34 0d 0a 20 20`
  - Context: `...           ????? ???? = 20 / 4 >>>?????<<< ???? = 17 % 5
            ???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 964, offset 39769, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 32 30 20 2f 20 34 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...?? = 20 / 4
            ????? >>>????<<< = 17 % 5
            ????? ??...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 965, offset 39796, length 5):
  - Location: `string_literal`
  - Hex context: `2f 20 34 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 31 37 20 25 20 35 0d 0a 20 20`
  - Context: `...           ????? ???? = 17 % 5 >>>?????<<< ????? = 10 + 2 * 3
        "#...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 965, offset 39802, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 31 37 20 25 20 35 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...?? = 17 % 5
            ????? >>>?????<<< = 10 + 2 * 3
        "#;
   ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 968, offset 39905, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 31 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 1 (?????????): {:?}", ...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 33** (line 968, offset 39909, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 31 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 1 (?????????): {:?}", result.e...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 968, offset 39920, length 9):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 1 ( >>>?????????<<< ): {:?}", result.err());

  ...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 35** (line 970, offset 39975, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 2: ?????? ?? ?????? — if, whil...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 970, offset 39986, length 6):
  - Location: `comment`
  - Hex context: `22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 2: >>>??????<<< ?? ?????? — if, while, for, lo...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 37** (line 970, offset 39996, length 6):
  - Location: `comment`
  - Hex context: `65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 32 3a 20`
  - Context: `...// ====== ??????? 2: ?????? ?? >>>??????<<< — if, while, for, loop ======...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 972, offset 40074, length 5):
  - Location: `string_literal`
  - Hex context: `6f 6f 70 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 32 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level2 = r#" >>>?????<<< ? = 10
            ??? ? > 5 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 39** (line 973, offset 40100, length 3):
  - Location: `string_literal`
  - Hex context: `76 65 6c 32 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20`
  - Context: `... r#"
            ????? ? = 10 >>>???<<< ? > 5 {
                ? = ?...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 40** (line 976, offset 40167, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...? = ? + 1
            } >>>???<<< ? < 0 {
                ? = 0...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 41** (line 978, offset 40217, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 20 3c 20 30 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 30 0d 0a 20 20 20 20`
  - Context: `...          ? = 0
            } >>>????<<< {
                ? = 100
  ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 42** (line 981, offset 40277, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 31 30 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...? = 100
            } >>>?????<<< ? > 0 {
                ? = ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 43** (line 986, offset 40417, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 32 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 2 (?????? ?? ??????): ...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 44** (line 986, offset 40421, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 32 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 2 (?????? ?? ??????): {:?}", r...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 45** (line 986, offset 40432, length 6):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 2 ( >>>??????<<< ?? ??????): {:?}", result.err(...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 46** (line 986, offset 40442, length 6):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 32 20 28`
  - Context: `...k(), "??? ??????? 2 (?????? ?? >>>??????<<< ): {:?}", result.err());

  ...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 47** (line 988, offset 40494, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 3: ?????? — ?????? ???????? re...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 48** (line 988, offset 40505, length 6):
  - Location: `comment`
  - Hex context: `22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 3: >>>??????<<< — ?????? ???????? return =====...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 49** (line 988, offset 40516, length 6):
  - Location: `comment`
  - Hex context: `72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 33 3a 20 3f`
  - Context: `... ====== ??????? 3: ?????? — ?? >>>??????<<< ??????? return ======
       ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 50** (line 988, offset 40523, length 8):
  - Location: `comment`
  - Hex context: `0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 33 3a 20 3f 3f 3f 3f 3f 3f 20 e2`
  - Context: `... ??????? 3: ?????? — ?????? ?? >>>????????<<< eturn ======
        let leve...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 51** (line 990, offset 40585, length 4):
  - Location: `string_literal`
  - Hex context: `75 72 6e 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 33 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level3 = r#" >>>????<<< ???(?, ?) {
                ?...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 52** (line 990, offset 40590, length 3):
  - Location: `string_literal`
  - Hex context: `3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 33 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...level3 = r#"
            ???? >>>???<<< (?, ?) {
                ????...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 53** (line 991, offset 40619, length 4):
  - Location: `string_literal`
  - Hex context: `23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ???? ???(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 54** (line 993, offset 40658, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>????<<< ???(?) {
                ????...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 55** (line 993, offset 40663, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>???<<< (?) {
                ???? ? ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 56** (line 994, offset 40689, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 28 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ???(?) { >>>????<<< ? * 2
            }
        ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 57** (line 996, offset 40728, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 32 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? * 2
            } >>>????<<< ????_???????() {
            ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 58** (line 996, offset 40733, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2a 20 32 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>????<<< _???????() {
                ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 59** (line 996, offset 40738, length 7):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 20 3f 20 2a 20 32 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...     }
            ???? ????_ >>>???????<<< () {
                ????? ? ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 60** (line 997, offset 40767, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ????_???????() { >>>?????<<< ? = 1
            }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 61** (line 999, offset 40807, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...????? ? = 1
            } >>>?????<<< ? = ???(5, 3)
            ???...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 62** (line 999, offset 40817, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 20 3d 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
            ????? ? = >>>???<<< (5, 3)
            ????? ? = ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 63** (line 1000, offset 40840, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 28 35 2c 20 33 29 0d 0a 20 20`
  - Context: `...           ????? ? = ???(5, 3) >>>?????<<< ? = ???(???(2, 3))
        "#...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 64** (line 1000, offset 40850, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 28 35 2c 20 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?(5, 3)
            ????? ? = >>>???<<< (???(2, 3))
        "#;
    ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 65** (line 1000, offset 40854, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 28 35 2c 20 33 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f`
  - Context: `...3)
            ????? ? = ???( >>>???<<< (2, 3))
        "#;
        ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 66** (line 1003, offset 40949, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 33 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 3 (??????): {:?}", res...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 67** (line 1003, offset 40953, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 33 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 3 (??????): {:?}", result.err(...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 68** (line 1003, offset 40964, length 6):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 3 ( >>>??????<<< ): {:?}", result.err());

  ...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 69** (line 1005, offset 41016, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 4: closures — ???? ??????? ?? ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 70** (line 1005, offset 41040, length 4):
  - Location: `comment`
  - Hex context: `28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 34 3a 20 63 6c 6f`
  - Context: `...===== ??????? 4: closures — ?? >>>????<<< ?????? ?? ??????? ??? ======
...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 71** (line 1005, offset 41045, length 7):
  - Location: `comment`
  - Hex context: `0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 34 3a 20 63 6c 6f 73 75 72 65 73`
  - Context: `... ??????? 4: closures — ???? ?? >>>???????<<< ? ??????? ??? ======
        ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 72** (line 1005, offset 41056, length 7):
  - Location: `comment`
  - Hex context: `2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 34 3a 20 63 6c 6f 73 75 72 65 73 20 e2 80 94 20 3f 3f 3f 3f 20 3f`
  - Context: `... closures — ???? ??????? ?? ?? >>>???????<<< ?? ======
        let level4 ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 73** (line 1005, offset 41064, length 3):
  - Location: `comment`
  - Hex context: `3d 20 3f 3f 3f 3f 3f 3f 3f 20 34 3a 20 63 6c 6f 73 75 72 65 73 20 e2 80 94 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...s — ???? ??????? ?? ??????? ?? >>>???<<< =====
        let level4 = r#...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 74** (line 1007, offset 41114, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 34 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level4 = r#" >>>?????<<< ????_?????? = || { 42 }
     ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 75** (line 1007, offset 41120, length 4):
  - Location: `string_literal`
  - Hex context: `3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 34 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...evel4 = r#"
            ????? >>>????<<< _?????? = || { 42 }
         ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 76** (line 1007, offset 41125, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 34 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...= r#"
            ????? ????_ >>>??????<<< = || { 42 }
            ?????...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 77** (line 1008, offset 41157, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 20 3d 20 7c 7c 20 7b 20 34 32 20 7d 0d 0a 20 20`
  - Context: `...????? ????_?????? = || { 42 } >>>?????<<< ? = 5
            ????? ?????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 78** (line 1009, offset 41182, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 7c 7c 20 7b 20 34 32 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `... 42 }
            ????? ? = 5 >>>?????<<< ??????_????? = || { ? + 1 }
 ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 79** (line 1009, offset 41188, length 6):
  - Location: `string_literal`
  - Hex context: `20 34 32 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...????? ? = 5
            ????? >>>??????<<< _????? = || { ? + 1 }
       ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 80** (line 1009, offset 41195, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f`
  - Context: `...= 5
            ????? ??????_ >>>?????<<< = || { ? + 1 }
            ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 81** (line 1010, offset 41229, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...?? ??????_????? = || { ? + 1 } >>>?????<<< ????? = ??? || { ? + 1 }
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 82** (line 1010, offset 41235, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...| { ? + 1 }
            ????? >>>?????<<< = ??? || { ? + 1 }
          ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 83** (line 1010, offset 41243, length 3):
  - Location: `string_literal`
  - Hex context: `3f 5f 3f 3f 3f 3f 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f`
  - Context: `...1 }
            ????? ????? = >>>???<<< || { ? + 1 }
            ????...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 84** (line 1011, offset 41273, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ????? = ??? || { ? + 1 } >>>?????<<< ??_????? = |?| { ? * 2 }
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 85** (line 1011, offset 41282, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? + 1 }
            ????? ??_ >>>?????<<< = |?| { ? * 2 }
        "#;
...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 86** (line 1014, offset 41388, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 34 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 4 (closures): {:?}", r...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 87** (line 1014, offset 41392, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 34 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 4 (closures): {:?}", result.er...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 88** (line 1016, offset 41457, length 7):
  - Location: `comment`
  - Hex context: `75 72 65 73 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 5: ??????? closure ?? ??? ====...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 89** (line 1016, offset 41468, length 7):
  - Location: `comment`
  - Hex context: `22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 5: >>>???????<<< closure ?? ??? ======
       ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 90** (line 1016, offset 41487, length 3):
  - Location: `comment`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 35 3a 20 3f 3f 3f 3f 3f 3f 3f 20 63`
  - Context: `... ??????? 5: ??????? closure ?? >>>???<<< ======
        let level5 = r...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 91** (line 1018, offset 41537, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 35 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level5 = r#" >>>?????<<< ? = 5
            ????? ? = |...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 92** (line 1019, offset 41562, length 5):
  - Location: `string_literal`
  - Hex context: `65 76 65 6c 35 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...= r#"
            ????? ? = 5 >>>?????<<< ? = || { ? + 1 }
            ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 93** (line 1020, offset 41598, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ? = || { ? + 1 } >>>?????<<< ????? = ?()
        "#;

  ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 94** (line 1020, offset 41604, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...| { ? + 1 }
            ????? >>>?????<<< = ?()
        "#;

        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 95** (line 1023, offset 41650, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 28 29 0d 0a 20 20 20 20 20 20 20 20 22 23 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...      "#;

        // ====== >>>???????<<< 5?: move closure ======
     ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 96** (line 1025, offset 41723, length 5):
  - Location: `string_literal`
  - Hex context: `65 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 5f 6c 65 76 65 6c 35 62 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...==
        let _level5b = r#" >>>?????<<< ? = 5
            ????? ? = ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 97** (line 1026, offset 41748, length 5):
  - Location: `string_literal`
  - Hex context: `76 65 6c 35 62 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...= r#"
            ????? ? = 5 >>>?????<<< ? = ??? || { ? + 1 }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 98** (line 1026, offset 41758, length 3):
  - Location: `string_literal`
  - Hex context: `22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? ? = 5
            ????? ? = >>>???<<< || { ? + 1 }
        "#;
   ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 99** (line 1029, offset 41859, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 35 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 5 (??????? closure): {...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 100** (line 1029, offset 41863, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 35 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 5 (??????? closure): {:?}", re...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 101** (line 1029, offset 41874, length 7):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 5 ( >>>???????<<< closure): {:?}", result.err())...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 102** (line 1031, offset 41935, length 7):
  - Location: `comment`
  - Hex context: `73 75 72 65 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 6: ??????? (structs) ======
 ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 103** (line 1031, offset 41946, length 7):
  - Location: `comment`
  - Hex context: `22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 6: >>>???????<<< (structs) ======
        let ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 104** (line 1033, offset 42010, length 4):
  - Location: `string_literal`
  - Hex context: `74 73 29 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 36 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level6 = r#" >>>????<<< ???? {
                ?: ???...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 105** (line 1033, offset 42015, length 4):
  - Location: `string_literal`
  - Hex context: `3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 36 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...level6 = r#"
            ???? >>>????<<< {
                ?: ???
   ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 106** (line 1034, offset 42042, length 3):
  - Location: `string_literal`
  - Hex context: `20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ???? {
                ?: >>>???<<< ?: ???
            }...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 107** (line 1035, offset 42066, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20`
  - Context: `...    ?: ???
                ?: >>>???<<< }
            ????? ? = ???? ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 108** (line 1037, offset 42098, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...?: ???
            } >>>?????<<< ? = ???? { ?: 10, ?: 20 }
   ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 109** (line 1037, offset 42108, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
            ????? ? = >>>????<<< { ?: 10, ?: 20 }
        "#;...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 110** (line 1040, offset 42214, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 36 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 6 (???????): {:?}", re...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 111** (line 1040, offset 42218, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 36 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 6 (???????): {:?}", result.err...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 112** (line 1040, offset 42229, length 7):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 6 ( >>>???????<<< ): {:?}", result.err());

  ...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 113** (line 1042, offset 42282, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 7: ??????? ? ??? print ======...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 114** (line 1042, offset 42293, length 7):
  - Location: `comment`
  - Hex context: `22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 7: >>>???????<<< ? ??? print ======
        le...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 115** (line 1042, offset 42303, length 3):
  - Location: `comment`
  - Hex context: `65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 37 3a 20`
  - Context: `...// ====== ??????? 7: ??????? ? >>>???<<< print ======
        let leve...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 116** (line 1044, offset 42359, length 5):
  - Location: `string_literal`
  - Hex context: `69 6e 74 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 37 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level7 = r#" >>>?????<<< ? = "????? ???????"
         ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 117** (line 1044, offset 42370, length 5):
  - Location: `other`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 37 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...= r#"
            ????? ? = " >>>?????<<< ???????"
            ????(?)...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 118** (line 1044, offset 42376, length 7):
  - Location: `other`
  - Hex context: `20 20 20 6c 65 74 20 6c 65 76 65 6c 37 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
            ????? ? = "????? >>>???????<<< "
            ????(?)
      ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 119** (line 1045, offset 42398, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 22 0d 0a 20 20`
  - Context: `...????? ? = "????? ???????" >>>????<<< (?)
        "#;
        let ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 120** (line 1048, offset 42490, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 37 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 7 (??????? ????????): ...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 121** (line 1048, offset 42494, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 37 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 7 (??????? ????????): {:?}", r...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 122** (line 1048, offset 42505, length 7):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 7 ( >>>???????<<< ????????): {:?}", result.err()...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 123** (line 1048, offset 42513, length 8):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 37`
  - Context: `..._ok(), "??? ??????? 7 (??????? >>>????????<<< ): {:?}", result.err());

  ...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 124** (line 1050, offset 42567, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 8: closures ??????? ======
  ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 125** (line 1050, offset 42587, length 7):
  - Location: `comment`
  - Hex context: `2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 38 3a`
  - Context: `... // ====== ??????? 8: closures >>>???????<<< ======
        let level8 = r...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 126** (line 1052, offset 42641, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 38 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level8 = r#" >>>?????<<< ? = 10
            ????? ????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 127** (line 1053, offset 42667, length 5):
  - Location: `string_literal`
  - Hex context: `76 65 6c 38 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20`
  - Context: `... r#"
            ????? ? = 10 >>>?????<<< ???? = || {
                ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 128** (line 1053, offset 42673, length 4):
  - Location: `string_literal`
  - Hex context: `20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...???? ? = 10
            ????? >>>????<<< = || {
                ????? ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 129** (line 1054, offset 42702, length 5):
  - Location: `string_literal`
  - Hex context: `30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 7c 7c 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...
            ????? ???? = || { >>>?????<<< ? = || { ? + 1 }
            ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 130** (line 1055, offset 42742, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = || { ? + 1 } >>>????<<< ?()
            }
        "#...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 131** (line 1059, offset 42850, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 38 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 8 (closures ???????): ...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 132** (line 1059, offset 42854, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 38 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 8 (closures ???????): {:?}", r...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 133** (line 1059, offset 42874, length 7):
  - Location: `string_literal`
  - Hex context: `20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 38 20`
  - Context: `...ok(), "??? ??????? 8 (closures >>>???????<<< ): {:?}", result.err());

  ...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 134** (line 1061, offset 42927, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 9: ??????? ????? — ???? + clos...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 135** (line 1061, offset 42938, length 7):
  - Location: `comment`
  - Hex context: `22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f`
  - Context: `...
        // ====== ??????? 9: >>>???????<<< ????? — ???? + closures + stru...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 136** (line 1061, offset 42946, length 5):
  - Location: `comment`
  - Hex context: `74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 39`
  - Context: `...  // ====== ??????? 9: ??????? >>>?????<<< — ???? + closures + structs ==...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 137** (line 1061, offset 42956, length 4):
  - Location: `comment`
  - Hex context: `0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 39 3a 20 3f 3f 3f 3f 3f 3f 3f 20`
  - Context: `... ??????? 9: ??????? ????? — ?? >>>????<<< closures + structs ======
   ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 138** (line 1063, offset 43028, length 4):
  - Location: `string_literal`
  - Hex context: `63 74 73 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 39 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...====
        let level9 = r#" >>>????<<< ???? {
                ?: ???...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 139** (line 1063, offset 43033, length 4):
  - Location: `string_literal`
  - Hex context: `3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 39 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...level9 = r#"
            ???? >>>????<<< {
                ?: ???
   ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 140** (line 1064, offset 43060, length 3):
  - Location: `string_literal`
  - Hex context: `20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ???? {
                ?: >>>???<<< ?: ???
            }...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 141** (line 1065, offset 43084, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20`
  - Context: `...    ?: ???
                ?: >>>???<<< }
            ???? ?????_????...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 142** (line 1067, offset 43116, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...?: ???
            } >>>????<<< ?????_????(?, ?) {
          ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 143** (line 1067, offset 43121, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>?????<<< _????(?, ?) {
               ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 144** (line 1067, offset 43127, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3a 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...    }
            ???? ?????_ >>>????<<< (?, ?) {
                ????...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 145** (line 1068, offset 43157, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ?????_????(?, ?) { >>>????<<< ???? { ?: ?, ?: ? }
         ...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 146** (line 1068, offset 43162, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 5f 3f 3f 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...(?, ?) {
                ???? >>>????<<< { ?: ?, ?: ? }
            }...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 147** (line 1070, offset 43210, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 20 7b 20 3f 3a 20 3f 2c 20 3f 3a 20 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `... { ?: ?, ?: ? }
            } >>>?????<<< ? = ?????_????(1, 2)
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 148** (line 1070, offset 43220, length 5):
  - Location: `string_literal`
  - Hex context: `3a 20 3f 2c 20 3f 3a 20 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
            ????? ? = >>>?????<<< _????(1, 2)
        "#;
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 149** (line 1070, offset 43226, length 4):
  - Location: `string_literal`
  - Hex context: `3a 20 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20`
  - Context: `...
            ????? ? = ?????_ >>>????<<< (1, 2)
        "#;
        l...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 150** (line 1073, offset 43321, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 6c 65 76 65 6c 39 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 9 (??????? ?????): {:?...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 151** (line 1073, offset 43325, length 7):
  - Location: `string_literal`
  - Hex context: `63 6b 28 6c 65 76 65 6c 39 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 9 (??????? ?????): {:?}", resu...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 152** (line 1073, offset 43336, length 7):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f`
  - Context: `...sult.is_ok(), "??? ??????? 9 ( >>>???????<<< ?????): {:?}", result.err());...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 153** (line 1073, offset 43344, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 39`
  - Context: `..._ok(), "??? ??????? 9 (??????? >>>?????<<< ): {:?}", result.err());

  ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 154** (line 1075, offset 43395, length 7):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 29 3a 20 7b 3a 3f 7d 22 2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...t.err());

        // ====== >>>???????<<< 10: ???? ?????? ??????? ?? ???...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 155** (line 1075, offset 43407, length 4):
  - Location: `comment`
  - Hex context: `2c 20 72 65 73 75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f`
  - Context: `...
        // ====== ??????? 10: >>>????<<< ?????? ??????? ?? ?????/??? ==...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 156** (line 1075, offset 43412, length 6):
  - Location: `comment`
  - Hex context: `75 6c 74 2e 65 72 72 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...    // ====== ??????? 10: ???? >>>??????<<< ??????? ?? ?????/??? ======
 ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 157** (line 1075, offset 43419, length 7):
  - Location: `comment`
  - Hex context: `28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 31 30 3a 20 3f 3f`
  - Context: `...====== ??????? 10: ???? ?????? >>>???????<<< ?? ?????/??? ======
        l...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 158** (line 1075, offset 43430, length 5):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 2f 2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 31 30 3a 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f`
  - Context: `...??? 10: ???? ?????? ??????? ?? >>>?????<<< /??? ======
        let level...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 159** (line 1075, offset 43436, length 3):
  - Location: `comment`
  - Hex context: `2f 20 3d 3d 3d 3d 3d 3d 20 3f 3f 3f 3f 3f 3f 3f 20 31 30 3a 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `... ???? ?????? ??????? ?? ?????/ >>>???<<< ======
        let level10 = ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 160** (line 1077, offset 43487, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3d 3d 3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 31 30 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...===
        let level10 = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 161** (line 1077, offset 43492, length 6):
  - Location: `string_literal`
  - Hex context: `3d 3d 3d 3d 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 6c 65 76 65 6c 31 30 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...evel10 = r#"
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 162** (line 1078, offset 43520, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = 0
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 163** (line 1079, offset 43549, length 5):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 0 >>>?????<<< ? < 5 {
                    ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 164** (line 1082, offset 43630, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 20 3d 20 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...? = ? + 1
                } >>>???<<< ? == 5 {
                    ...`
  - Expected: `ذات`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 165** (line 1084, offset 43691, length 4):
  - Location: `string_literal`
  - Hex context: `7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 31 30 30 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...    ? = 100
                } >>>????<<< {
                    ? = 0
...`
  - Expected: `شامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 166** (line 1090, offset 43844, length 3):
  - Location: `string_literal`
  - Hex context: `63 68 65 63 6b 28 6c 65 76 65 6c 31 30 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ??????? 10 (???? ??????): {:?}...`
  - Expected: `ذات`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 167** (line 1090, offset 43848, length 7):
  - Location: `string_literal`
  - Hex context: `6b 28 6c 65 76 65 6c 31 30 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>???????<<< 10 (???? ??????): {:?}", resul...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 168** (line 1090, offset 43860, length 4):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ult.is_ok(), "??? ??????? 10 ( >>>????<<< ??????): {:?}", result.err());...`
  - Expected: `شامل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 169** (line 1090, offset 43865, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...is_ok(), "??? ??????? 10 (???? >>>??????<<< ): {:?}", result.err());
    ...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_closure_as_function_arg (line 609)

- Status: ANALYZED
- Total 0x3F bytes: 51
- Corrupted runs (3+): 11
- Confidence: H:11 M:0 L:0
- Repairability: Automatic

  **Run 1** (line 612, offset 25500, length 5):
  - Location: `string_literal`
  - Hex context: `6e 63 74 69 6f 6e 5f 61 72 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `..._arg() {
        let code = " >>>?????<<< ? = 5
            ????(|| { ?...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 613, offset 25525, length 4):
  - Location: `string_literal`
  - Hex context: `65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...e = "
            ????? ? = 5 >>>????<<< (|| { ? + 1 })
        ";
  ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 3** (line 619, offset 25845, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 4** (line 619, offset 25851, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 5** (line 632, offset 26366, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 6** (line 632, offset 26370, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 632, offset 26376, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 641, offset 26668, length 3):
  - Location: `string_literal`
  - Hex context: `20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_0"), " >>>???<<< ?? ????? ??? ???? closure");
...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 9** (line 641, offset 26675, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29`
  - Context: `...ntains("w_closure_0"), "??? ?? >>>?????<<< ??? ???? closure");
    }

...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 641, offset 26681, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_0"), "??? ?? ????? >>>???<<< ???? closure");
    }

    ...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 641, offset 26685, length 4):
  - Location: `string_literal`
  - Hex context: `72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...closure_0"), "??? ?? ????? ??? >>>????<<< closure");
    }

    /// ?...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_end_to_end_closure_call_struct_field_access (line 773)

- Status: ANALYZED
- Total 0x3F bytes: 121
- Corrupted runs (3+): 25
- Confidence: H:10 M:11 L:4
- Repairability: Manual Required

  **Run 1** (line 776, offset 32290, length 4):
  - Location: `string_literal`
  - Hex context: `65 6c 64 5f 61 63 63 65 73 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...cess() {
        let code = " >>>????<<< ???? { ???: ??? }
           ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 776, offset 32295, length 4):
  - Location: `string_literal`
  - Hex context: `63 63 65 73 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>????<<< { ???: ??? }
            ????...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 776, offset 32302, length 3):
  - Location: `string_literal`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `...e = "
            ???? ???? { >>>???<<< : ??? }
            ????? ? =...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 776, offset 32307, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f`
  - Context: `...
            ???? ???? { ???: >>>???<<< }
            ????? ? = ???? ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 777, offset 32326, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20`
  - Context: `...???? ???? { ???: ??? } >>>?????<<< ? = ???? { ???: 10 }
        ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 777, offset 32336, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...: ??? }
            ????? ? = >>>????<<< { ???: 10 }
            ?????...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 777, offset 32343, length 3):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
            ????? ? = ???? { >>>???<<< : 10 }
            ????? ? = ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 778, offset 32366, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 31 30 20 7d 0d 0a 20 20`
  - Context: `...????? ? = ???? { ???: 10 } >>>?????<<< ? = || { ?.??? + 1 }
        ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 778, offset 32383, length 3):
  - Location: `string_literal`
  - Hex context: `20 3d 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 31 30 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
            ????? ? = || { ?. >>>???<<< + 1 }
            ????? resul...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 779, offset 32406, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 2e 3f 3f 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ? = || { ?.??? + 1 } >>>?????<<< result = ?()
        ";
    ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 785, offset 32726, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 785, offset 32732, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 789, offset 32904, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 789, offset 32910, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 799, offset 33331, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 800, offset 33406, length 3):
  - Location: `string_literal`
  - Hex context: `6f 72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e`
  - Context: `...t!(mir_functions.len() >= 2, " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 800, offset 33413, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32`
  - Context: `..._functions.len() >= 2, "??? ?? >>>?????<<< ??? ????? ?????? (?????? + clo...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 18** (line 800, offset 33419, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f`
  - Context: `...ions.len() >= 2, "??? ?? ????? >>>???<<< ????? ?????? (?????? + closure...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 800, offset 33423, length 5):
  - Location: `string_literal`
  - Hex context: `73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `....len() >= 2, "??? ?? ????? ??? >>>?????<<< ?????? (?????? + closure)");
...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 800, offset 33429, length 6):
  - Location: `string_literal`
  - Hex context: `6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `... >= 2, "??? ?? ????? ??? ????? >>>??????<<< (?????? + closure)");

     ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 800, offset 33437, length 6):
  - Location: `string_literal`
  - Hex context: `74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + closure)");

        let i...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 809, offset 33733, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64`
  - Context: `...sert!(ir.contains("define"), " >>>???<<< ?? ????? ??? define ??????");...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 23** (line 809, offset 33740, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64 65 66 69 6e 65 22 29`
  - Context: `...ir.contains("define"), "??? ?? >>>?????<<< ??? define ??????");
    }
...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 24** (line 809, offset 33746, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64 65 66 69 6e 65 22 29 2c 20 22 3f 3f 3f`
  - Context: `...tains("define"), "??? ?? ????? >>>???<<< define ??????");
    }

   ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 25** (line 809, offset 33757, length 6):
  - Location: `string_literal`
  - Hex context: `21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64 65 66 69 6e 65 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...ne"), "??? ?? ????? ??? define >>>??????<<< ");
    }

    /// ?????? ?...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_closure_call_with_capture (line 813)

- Status: ANALYZED
- Total 0x3F bytes: 239
- Corrupted runs (3+): 43
- Confidence: H:11 M:4 L:28
- Repairability: Manual Required

  **Run 1** (line 816, offset 33957, length 5):
  - Location: `string_literal`
  - Hex context: `74 68 5f 63 61 70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...ture() {
        let code = " >>>?????<<< ? = 5
            ????? ? = |...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 817, offset 33982, length 5):
  - Location: `string_literal`
  - Hex context: `65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...e = "
            ????? ? = 5 >>>?????<<< ? = || { ? + 1 }
            ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 818, offset 34018, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ? = || { ? + 1 } >>>?????<<< result = ?()
        ";
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 824, offset 34338, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 824, offset 34344, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 828, offset 34516, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 828, offset 34522, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 838, offset 34943, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 841, offset 35045, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20`
  - Context: `...ons.len() >= 2,
            " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 841, offset 35052, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...n() >= 2,
            "??? ?? >>>?????<<< ??? ????? ?????? (?????? + clo...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 841, offset 35058, length 3):
  - Location: `string_literal`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 2,
            "??? ?? ????? >>>???<<< ????? ?????? (?????? + closure...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 841, offset 35062, length 5):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...
            "??? ?? ????? ??? >>>?????<<< ?????? (?????? + closure): {}"...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 841, offset 35068, length 6):
  - Location: `string_literal`
  - Hex context: `2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< (?????? + closure): {}",
    ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 841, offset 35076, length 6):
  - Location: `string_literal`
  - Hex context: `3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + closure): {}",
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 845, offset 35159, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20`
  - Context: `...en()
        );

        // >>>??????<<< ?? ?? ???? closure ?????? ????...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 845, offset 35172, length 4):
  - Location: `comment`
  - Hex context: `69 6f 6e 73 2e 6c 65 6e 28 29 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `... );

        // ?????? ?? ?? >>>????<<< closure ?????? ??????? ???????...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 845, offset 35185, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...  // ?????? ?? ?? ???? closure >>>??????<<< ??????? ??????? ?? param
    ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 845, offset 35192, length 7):
  - Location: `comment`
  - Hex context: `29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75`
  - Context: `...???? ?? ?? ???? closure ?????? >>>???????<<< ??????? ?? param
        let ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 845, offset 35200, length 7):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 20 3f 3f 3f 3f 3f`
  - Context: `...?? ???? closure ?????? ??????? >>>???????<<< ?? param
        let closure_...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 848, offset 35351, length 3):
  - Location: `string_literal`
  - Hex context: `65 72 65 66 28 29 20 3d 3d 20 53 6f 6d 65 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 0d 0a 20 20 20 20 20 20 20 20 7d`
  - Context: `...osure_0")
        }).expect(" >>>???<<< ???? ???? closure");
        ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 21** (line 848, offset 35355, length 4):
  - Location: `string_literal`
  - Hex context: `28 29 20 3d 3d 20 53 6f 6d 65 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 0d 0a 20 20 20 20 20 20 20 20 7d 29 2e 65 78`
  - Context: `...re_0")
        }).expect("??? >>>????<<< ???? closure");
        asser...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 22** (line 848, offset 35360, length 4):
  - Location: `string_literal`
  - Hex context: `20 53 6f 6d 65 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 0d 0a 20 20 20 20 20 20 20 20 7d 29 2e 65 78 70 65 63 74 28`
  - Context: `...)
        }).expect("??? ???? >>>????<<< closure");
        assert!(
...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 23** (line 851, offset 35452, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 63 6c 6f 73 75 72 65 5f 66 75 6e 63 2e 70 61 72 61 6d 5f 63 6f 75 6e 74 20 3e 3d 20 31 2c 0d 0a 20 20 20`
  - Context: `...ram_count >= 1,
            " >>>???<<< ?? ????? ???? closure ??? ????...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 24** (line 851, offset 35459, length 5):
  - Location: `string_literal`
  - Hex context: `6f 73 75 72 65 5f 66 75 6e 63 2e 70 61 72 61 6d 5f 63 6f 75 6e 74 20 3e 3d 20 31 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...unt >= 1,
            "??? ?? >>>?????<<< ???? closure ??? ????? ???????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 851, offset 35465, length 4):
  - Location: `string_literal`
  - Hex context: `66 75 6e 63 2e 70 61 72 61 6d 5f 63 6f 75 6e 74 20 3e 3d 20 31 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 1,
            "??? ?? ????? >>>????<<< closure ??? ????? ??????? ????...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 26** (line 851, offset 35478, length 3):
  - Location: `string_literal`
  - Hex context: `75 6e 74 20 3e 3d 20 31 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...    "??? ?? ????? ???? closure >>>???<<< ????? ??????? ?????? ????????:...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 27** (line 851, offset 35482, length 5):
  - Location: `string_literal`
  - Hex context: `3e 3d 20 31 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 63 6c`
  - Context: `..."??? ?? ????? ???? closure ??? >>>?????<<< ??????? ?????? ????????: {}",...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 851, offset 35488, length 7):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 20`
  - Context: `...? ????? ???? closure ??? ????? >>>???????<<< ?????? ????????: {}",
       ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 851, offset 35496, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...???? closure ??? ????? ??????? >>>??????<<< ????????: {}",
            cl...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 851, offset 35503, length 8):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...osure ??? ????? ??????? ?????? >>>????????<<< : {}",
            closure_fu...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 862, offset 35848, length 3):
  - Location: `string_literal`
  - Hex context: `20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_0"), " >>>???<<< ?? ????? ??? ???? closure");
...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 32** (line 862, offset 35855, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29`
  - Context: `...ntains("w_closure_0"), "??? ?? >>>?????<<< ??? ???? closure");
        /...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 862, offset 35861, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_0"), "??? ?? ????? >>>???<<< ???? closure");
        // ??...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 34** (line 862, offset 35865, length 4):
  - Location: `string_literal`
  - Hex context: `72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...closure_0"), "??? ?? ????? ??? >>>????<<< closure");
        // ?????? ...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 35** (line 863, offset 35893, length 6):
  - Location: `comment`
  - Hex context: `22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 22 29 3b 0d 0a 20`
  - Context: `...?? ???? closure");
        // >>>??????<<< ?? ?? ???? closure ?????? capt...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 863, offset 35906, length 4):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 22 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...re");
        // ?????? ?? ?? >>>????<<< closure ?????? capture ?????? ...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 37** (line 863, offset 35919, length 6):
  - Location: `comment`
  - Hex context: `20 63 6c 6f 73 75 72 65 22 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...  // ?????? ?? ?? ???? closure >>>??????<<< capture ?????? ?? IR
        ...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 863, offset 35934, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 63 6c 6f 73 75 72 65 20 3f 3f 3f 3f 3f`
  - Context: `...?? ???? closure ?????? capture >>>??????<<< ?? IR
        assert!(ir.cont...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 39** (line 864, offset 35987, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 20 49 52 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22`
  - Context: `...ssert!(ir.contains("param"), " >>>???<<< ?? ????? ??? param ?? ????? ??...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 40** (line 864, offset 35994, length 5):
  - Location: `string_literal`
  - Hex context: `49 52 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 61 72 61 6d 22 29`
  - Context: `...(ir.contains("param"), "??? ?? >>>?????<<< ??? param ?? ????? ??????");
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 41** (line 864, offset 36000, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 61 72 61 6d 22 29 2c 20 22 3f 3f 3f`
  - Context: `...ntains("param"), "??? ?? ????? >>>???<<< param ?? ????? ??????");
    ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 42** (line 864, offset 36013, length 5):
  - Location: `string_literal`
  - Hex context: `28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 61 72 61 6d 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `..."), "??? ?? ????? ??? param ?? >>>?????<<< ??????");
    }

    /// ??...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 43** (line 864, offset 36019, length 6):
  - Location: `string_literal`
  - Hex context: `6e 74 61 69 6e 73 28 22 70 61 72 61 6d 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 70 61 72 61 6d`
  - Context: `...?? ?? ????? ??? param ?? ????? >>>??????<<< ");
    }

    /// ?????? ?...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_closure_capture_borrow (line 261)

- Status: NO_3PLUS_RUNS
- Total 0x3F bytes: 2
- No runs of 3+ consecutive 0x3F (only short/? operator runs)

### test_end_to_end_closure_capture_move (line 335)

- Status: NO_3PLUS_RUNS
- Total 0x3F bytes: 1
- No runs of 3+ consecutive 0x3F (only short/? operator runs)

### test_end_to_end_closure_capture_mut_borrow (line 298)

- Status: NO_3PLUS_RUNS
- Total 0x3F bytes: 1
- No runs of 3+ consecutive 0x3F (only short/? operator runs)

### test_end_to_end_closure_field_access_capture (line 735)

- Status: ANALYZED
- Total 0x3F bytes: 85
- Corrupted runs (3+): 18
- Confidence: H:5 M:4 L:9
- Repairability: Manual Required

  **Run 1** (line 738, offset 30761, length 4):
  - Location: `string_literal`
  - Hex context: `73 73 5f 63 61 70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...ture() {
        let code = " >>>????<<< ???? { ???: ??? }
           ...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 738, offset 30766, length 4):
  - Location: `string_literal`
  - Hex context: `70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>????<<< { ???: ??? }
            ????...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 3** (line 738, offset 30773, length 3):
  - Location: `string_literal`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `...e = "
            ???? ???? { >>>???<<< : ??? }
            ????? ? =...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 738, offset 30778, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f`
  - Context: `...
            ???? ???? { ???: >>>???<<< }
            ????? ? = ???? ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 739, offset 30797, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20`
  - Context: `...???? ???? { ???: ??? } >>>?????<<< ? = ???? { ???: 10 }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 739, offset 30807, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...: ??? }
            ????? ? = >>>????<<< { ???: 10 }
            ?????...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 739, offset 30814, length 3):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
            ????? ? = ???? { >>>???<<< : 10 }
            ????? ? = ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 740, offset 30837, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 31 30 20 7d 0d 0a 20 20`
  - Context: `...????? ? = ???? { ???: 10 } >>>?????<<< ? = || { ?.??? + 1 }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 740, offset 30854, length 3):
  - Location: `string_literal`
  - Hex context: `20 3d 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 31 30 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
            ????? ? = || { ?. >>>???<<< + 1 }
        ";
        let...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 746, offset 31165, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 746, offset 31171, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 750, offset 31343, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 750, offset 31349, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 760, offset 31770, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);

  ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 769, offset 32076, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64`
  - Context: `...sert!(ir.contains("define"), " >>>???<<< ?? ????? ??? define ??????");...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 769, offset 32083, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64 65 66 69 6e 65 22 29`
  - Context: `...ir.contains("define"), "??? ?? >>>?????<<< ??? define ??????");
    }
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 769, offset 32089, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64 65 66 69 6e 65 22 29 2c 20 22 3f 3f 3f`
  - Context: `...tains("define"), "??? ?? ????? >>>???<<< define ??????");
    }

   ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 18** (line 769, offset 32100, length 6):
  - Location: `string_literal`
  - Hex context: `21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 64 65 66 69 6e 65 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...ne"), "??? ?? ????? ??? define >>>??????<<< ");
    }

    /// ?????? ?...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_closure_move_ir_generation (line 537)

- Status: ANALYZED
- Total 0x3F bytes: 27
- Corrupted runs (3+): 5
- Confidence: H:1 M:0 L:4
- Repairability: Manual Required

  **Run 1** (line 540, offset 22691, length 5):
  - Location: `string_literal`
  - Hex context: `67 65 6e 65 72 61 74 69 6f 6e 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...tion() {
        let code = " >>>?????<<< ? = 5
            ????? ? = ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 541, offset 22716, length 5):
  - Location: `string_literal`
  - Hex context: `65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...e = "
            ????? ? = 5 >>>?????<<< ? = ??? || { ? + 1 }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 541, offset 22726, length 3):
  - Location: `string_literal`
  - Hex context: `22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? ? = 5
            ????? ? = >>>???<<< || { ? + 1 }
        ";
    ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 4** (line 547, offset 23044, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 547, offset 23050, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_closure_mut_borrow_ir_generation (line 493)

- Status: ANALYZED
- Total 0x3F bytes: 89
- Corrupted runs (3+): 17
- Confidence: H:7 M:7 L:3
- Repairability: Manual Required

  **Run 1** (line 496, offset 20997, length 5):
  - Location: `string_literal`
  - Hex context: `67 65 6e 65 72 61 74 69 6f 6e 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...tion() {
        let code = " >>>?????<<< ? = 5
            ????? ? = |...`
  - Expected: `متحرك`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 497, offset 21022, length 5):
  - Location: `string_literal`
  - Hex context: `65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...e = "
            ????? ? = 5 >>>?????<<< ? = || { ? = 10 }
        ";...`
  - Expected: `متحرك`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 503, offset 21347, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متحرك`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 4** (line 503, offset 21353, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متحرك`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 5** (line 507, offset 21525, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متحرك`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 6** (line 507, offset 21531, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 517, offset 21952, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);

  ...`
  - Expected: `متحرك`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 521, offset 22056, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20`
  - Context: `...ons.len() >= 2,
            " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 521, offset 22063, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...n() >= 2,
            "??? ?? >>>?????<<< ??? ????? ?????? (?????? + clo...`
  - Expected: `متحرك`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 521, offset 22069, length 3):
  - Location: `string_literal`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 2,
            "??? ?? ????? >>>???<<< ????? ?????? (?????? + closure...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 521, offset 22073, length 5):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...
            "??? ?? ????? ??? >>>?????<<< ?????? (?????? + closure): {}"...`
  - Expected: `متحرك`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 521, offset 22079, length 6):
  - Location: `string_literal`
  - Hex context: `2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< (?????? + closure): {}",
    ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 521, offset 22087, length 6):
  - Location: `string_literal`
  - Hex context: `3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + closure): {}",
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 533, offset 22482, length 3):
  - Location: `string_literal`
  - Hex context: `29 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_0"), " >>>???<<< ?? ????? ??? ???? closure");
...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 533, offset 22489, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29`
  - Context: `...ntains("w_closure_0"), "??? ?? >>>?????<<< ??? ???? closure");
    }

...`
  - Expected: `متحرك`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 533, offset 22495, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_0"), "??? ?? ????? >>>???<<< ???? closure");
    }

    ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 533, offset 22499, length 4):
  - Location: `string_literal`
  - Hex context: `72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...closure_0"), "??? ?? ????? ??? >>>????<<< closure");
    }

    /// ?...`
  - Expected: `غلاق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_end_to_end_closure_no_capture_ir_generation (line 573)

- Status: ANALYZED
- Total 0x3F bytes: 42
- Corrupted runs (3+): 7
- Confidence: H:0 M:0 L:7
- Repairability: Manual Required

  **Run 1** (line 576, offset 24090, length 5):
  - Location: `string_literal`
  - Hex context: `67 65 6e 65 72 61 74 69 6f 6e 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...tion() {
        let code = " >>>?????<<< ? = || { ????? ? = 5; ? + 1 }...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 576, offset 24105, length 5):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f`
  - Context: `... "
            ????? ? = || { >>>?????<<< ? = 5; ? + 1 }
        ";
  ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 582, offset 24427, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 582, offset 24433, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 586, offset 24605, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 586, offset 24611, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 596, offset 25032, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);

  ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_closure_with_params_and_capture (line 909)

- Status: ANALYZED
- Total 0x3F bytes: 119
- Corrupted runs (3+): 23
- Confidence: H:5 M:4 L:14
- Repairability: Manual Required

  **Run 1** (line 912, offset 37768, length 5):
  - Location: `string_literal`
  - Hex context: `6e 64 5f 63 61 70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...ture() {
        let code = " >>>?????<<< ? = 10
            ????? ? = ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 913, offset 37794, length 5):
  - Location: `string_literal`
  - Hex context: `74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20`
  - Context: `... = "
            ????? ? = 10 >>>?????<<< ? = |?| { ? + ? }
           ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 914, offset 37831, length 5):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 3f 7c 20 7b 20 3f 20 2b 20 3f 20 7d 0d 0a 20 20`
  - Context: `...????? ? = |?| { ? + ? } >>>?????<<< result = ?(5)
        ";
   ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 920, offset 38152, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 920, offset 38158, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 924, offset 38297, length 4):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 61 6e 61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20`
  - Context: `...lyze(&program);
        // ?? >>>????<<< ????? ????? ??? ??????? ??????...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 924, offset 38302, length 5):
  - Location: `comment`
  - Hex context: `20 20 61 6e 61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f`
  - Context: `...&program);
        // ?? ???? >>>?????<<< ????? ??? ??????? ??????? ??? ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 924, offset 38308, length 5):
  - Location: `comment`
  - Hex context: `79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 20 3f`
  - Context: `...am);
        // ?? ???? ????? >>>?????<<< ??? ??????? ??????? ??? closur...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 924, offset 38314, length 3):
  - Location: `comment`
  - Hex context: `6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f`
  - Context: `...        // ?? ???? ????? ????? >>>???<<< ??????? ??????? ??? closures ?...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 924, offset 38318, length 7):
  - Location: `comment`
  - Hex context: `7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...    // ?? ???? ????? ????? ??? >>>???????<<< ??????? ??? closures ???? ????...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 924, offset 38326, length 7):
  - Location: `comment`
  - Hex context: `72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...? ???? ????? ????? ??? ??????? >>>???????<<< ??? closures ???? ??????
    ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 924, offset 38334, length 3):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 2f 2f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...???? ????? ??? ??????? ??????? >>>???<<< closures ???? ??????
        ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 924, offset 38347, length 4):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...? ??????? ??????? ??? closures >>>????<<< ??????
        let all_progra...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 924, offset 38352, length 6):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 20 63 6c 6f 73`
  - Context: `...???? ??????? ??? closures ???? >>>??????<<< let all_programs: Vec<&Program...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 935, offset 38774, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20`
  - Context: `...ons.len() >= 2,
            " >>>???<<< ?? ????? ??? ????? ??????: {}"...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 935, offset 38781, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...n() >= 2,
            "??? ?? >>>?????<<< ??? ????? ??????: {}",
      ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 935, offset 38787, length 3):
  - Location: `string_literal`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 2,
            "??? ?? ????? >>>???<<< ????? ??????: {}",
          ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 935, offset 38791, length 5):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...
            "??? ?? ????? ??? >>>?????<<< ??????: {}",
            mir_...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 935, offset 38797, length 6):
  - Location: `string_literal`
  - Hex context: `2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< : {}",
            mir_functi...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 946, offset 39135, length 3):
  - Location: `string_literal`
  - Hex context: `20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_0"), " >>>???<<< ?? ????? ??? ???? closure");
...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 21** (line 946, offset 39142, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29`
  - Context: `...ntains("w_closure_0"), "??? ?? >>>?????<<< ??? ???? closure");
    }

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 946, offset 39148, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_0"), "??? ?? ????? >>>???<<< ???? closure");
    }

    ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 23** (line 946, offset 39152, length 4):
  - Location: `string_literal`
  - Hex context: `72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...closure_0"), "??? ?? ????? ??? >>>????<<< closure");
    }

    /// ?...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_end_to_end_move_closure_call_with_capture (line 868)

- Status: ANALYZED
- Total 0x3F bytes: 80
- Corrupted runs (3+): 16
- Confidence: H:6 M:0 L:10
- Repairability: Manual Required

  **Run 1** (line 871, offset 36219, length 5):
  - Location: `string_literal`
  - Hex context: `74 68 5f 63 61 70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...ture() {
        let code = " >>>?????<<< ? = 5
            ????? ? = ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 872, offset 36244, length 5):
  - Location: `string_literal`
  - Hex context: `65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...e = "
            ????? ? = 5 >>>?????<<< ? = ??? || { ? + 1 }
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 872, offset 36254, length 3):
  - Location: `string_literal`
  - Hex context: `22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? ? = 5
            ????? ? = >>>???<<< || { ? + 1 }
            ????...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 4** (line 873, offset 36284, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 3f 3f 3f 20 7c 7c 20 7b 20 3f 20 2b 20 31 20 7d 0d 0a 20 20`
  - Context: `...????? ? = ??? || { ? + 1 } >>>?????<<< result = ?()
        ";
    ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 879, offset 36604, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 879, offset 36610, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 894, offset 37151, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20`
  - Context: `...ons.len() >= 2,
            " >>>???<<< ?? ????? ??? ????? ?????? (???...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 894, offset 37158, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...n() >= 2,
            "??? ?? >>>?????<<< ??? ????? ?????? (?????? + clo...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 894, offset 37164, length 3):
  - Location: `string_literal`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `... 2,
            "??? ?? ????? >>>???<<< ????? ?????? (?????? + closure...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 894, offset 37168, length 5):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...
            "??? ?? ????? ??? >>>?????<<< ?????? (?????? + closure): {}"...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 894, offset 37174, length 6):
  - Location: `string_literal`
  - Hex context: `2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< (?????? + closure): {}",
    ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 894, offset 37182, length 6):
  - Location: `string_literal`
  - Hex context: `3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?? ?? ????? ??? ????? ?????? ( >>>??????<<< + closure): {}",
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 905, offset 37531, length 3):
  - Location: `string_literal`
  - Hex context: `20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_0"), " >>>???<<< ?? ????? ??? ???? closure");
...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 905, offset 37538, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29`
  - Context: `...ntains("w_closure_0"), "??? ?? >>>?????<<< ??? ???? closure");
    }

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 905, offset 37544, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_0"), "??? ?? ????? >>>???<<< ???? closure");
    }

    ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 905, offset 37548, length 4):
  - Location: `string_literal`
  - Hex context: `72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...closure_0"), "??? ?? ????? ??? >>>????<<< closure");
    }

    /// ?...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

### test_end_to_end_nested_closures (line 645)

- Status: ANALYZED
- Total 0x3F bytes: 191
- Corrupted runs (3+): 39
- Confidence: H:9 M:15 L:15
- Repairability: Manual Required

  **Run 1** (line 648, offset 26880, length 5):
  - Location: `string_literal`
  - Hex context: `64 5f 63 6c 6f 73 75 72 65 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...ures() {
        let code = " >>>?????<<< ? = 5
            ????? ? = |...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 649, offset 26905, length 5):
  - Location: `string_literal`
  - Hex context: `65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 35 0d 0a 20 20`
  - Context: `...e = "
            ????? ? = 5 >>>?????<<< ? = || {
                ????...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 650, offset 26937, length 5):
  - Location: `string_literal`
  - Hex context: `20 3d 20 35 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `... 5
            ????? ? = || { >>>?????<<< ?2 = || { ? + 1 }
           ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 658, offset 27300, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 658, offset 27306, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 663, offset 27444, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 61 6e 61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 0d 0a 20`
  - Context: `...alyze(&program);

        // >>>??????<<< ?? ??? ???? ????? ??????
    ...`
  - Expected: `متداخل`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 663, offset 27454, length 3):
  - Location: `comment`
  - Hex context: `61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20`
  - Context: `...gram);

        // ?????? ?? >>>???<<< ???? ????? ??????
        let...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 663, offset 27458, length 4):
  - Location: `comment`
  - Hex context: `65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...);

        // ?????? ?? ??? >>>????<<< ????? ??????
        let all_...`
  - Expected: `غلاق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 663, offset 27463, length 5):
  - Location: `comment`
  - Hex context: `61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...
        // ?????? ?? ??? ???? >>>?????<<< ??????
        let all_progra...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 663, offset 27469, length 6):
  - Location: `comment`
  - Hex context: `26 70 72 6f 67 72 61 6d 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 20 3f`
  - Context: `...   // ?????? ?? ??? ???? ????? >>>??????<<< let all_programs: Vec<&Program...`
  - Expected: `متداخل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 673, offset 27891, length 4):
  - Location: `comment`
  - Hex context: `73 2e 69 73 5f 65 6d 70 74 79 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f 20 4e 65 73 74 65 64 20 63 6c`
  - Context: `...         // Nested closures ?? >>>????<<< ????? MIR ???? ??? ????? ??? c...`
  - Expected: `غلاق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 673, offset 27896, length 5):
  - Location: `comment`
  - Hex context: `65 6d 70 74 79 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f 20 4e 65 73 74 65 64 20 63 6c 6f 73 75 72 65`
  - Context: `...    // Nested closures ?? ???? >>>?????<<< MIR ???? ??? ????? ??? capture...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 673, offset 27906, length 4):
  - Location: `comment`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f 20 4e 65 73 74 65 64 20 63 6c 6f 73 75 72 65 73 20 3f 3f 20 3f 3f 3f 3f 20`
  - Context: `...ted closures ?? ???? ????? MIR >>>????<<< ??? ????? ??? captures ??? ???...`
  - Expected: `غلاق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 673, offset 27911, length 3):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 2f 2f 20 4e 65 73 74 65 64 20 63 6c 6f 73 75 72 65 73 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...losures ?? ???? ????? MIR ???? >>>???<<< ????? ??? captures ??? ??????...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 673, offset 27915, length 5):
  - Location: `comment`
  - Hex context: `20 20 20 20 2f 2f 20 4e 65 73 74 65 64 20 63 6c 6f 73 75 72 65 73 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 4d 49 52`
  - Context: `...res ?? ???? ????? MIR ???? ??? >>>?????<<< ??? captures ??? ??????
     ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 673, offset 27921, length 3):
  - Location: `comment`
  - Hex context: `20 4e 65 73 74 65 64 20 63 6c 6f 73 75 72 65 73 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 4d 49 52 20 3f 3f 3f 3f 20`
  - Context: `... ???? ????? MIR ???? ??? ????? >>>???<<< captures ??? ??????
         ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 673, offset 27934, length 3):
  - Location: `comment`
  - Hex context: `72 65 73 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 4d 49 52 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...IR ???? ??? ????? ??? captures >>>???<<< ??????
            // ???? ??...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 673, offset 27938, length 6):
  - Location: `comment`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 4d 49 52 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 63 61 70`
  - Context: `...??? ??? ????? ??? captures ??? >>>??????<<< // ???? ??? ?????? ?????? ?? ?...`
  - Expected: `متداخل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 674, offset 27961, length 4):
  - Location: `comment`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 63 61 70 74 75 72 65 73 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20`
  - Context: `...res ??? ??????
            // >>>????<<< ??? ?????? ?????? ?? ???? ????...`
  - Expected: `غلاق`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 20** (line 674, offset 27966, length 3):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 20 63 61 70 74 75 72 65 73 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?? ??????
            // ???? >>>???<<< ?????? ?????? ?? ???? ?????? c...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 674, offset 27970, length 6):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 20 63 61 70 74 75 72 65 73 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f`
  - Context: `...?????
            // ???? ??? >>>??????<<< ?????? ?? ???? ?????? closure ...`
  - Expected: `متداخل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 22** (line 674, offset 27977, length 6):
  - Location: `comment`
  - Hex context: `70 74 75 72 65 73 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 20 3f`
  - Context: `...            // ???? ??? ?????? >>>??????<<< ?? ???? ?????? closure ??? ???...`
  - Expected: `متداخل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 23** (line 674, offset 27987, length 4):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...  // ???? ??? ?????? ?????? ?? >>>????<<< ?????? closure ??? ?????
    ...`
  - Expected: `غلاق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 24** (line 674, offset 27992, length 6):
  - Location: `comment`
  - Hex context: `3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...???? ??? ?????? ?????? ?? ???? >>>??????<<< closure ??? ?????
           ...`
  - Expected: `متداخل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 25** (line 674, offset 28007, length 3):
  - Location: `comment`
  - Hex context: `20 2f 2f 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `... ?????? ?? ???? ?????? closure >>>???<<< ?????
            assert!(
 ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 26** (line 674, offset 28011, length 5):
  - Location: `comment`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 63 6c`
  - Context: `...??? ?? ???? ?????? closure ??? >>>?????<<< assert!(
                mir_...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 677, offset 28100, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20`
  - Context: `...len() >= 2,
                " >>>???<<< ?? ????? ??? ????? ?????? clos...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 677, offset 28107, length 5):
  - Location: `string_literal`
  - Hex context: `69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...>= 2,
                "??? ?? >>>?????<<< ??? ????? ?????? closure: {}",...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 677, offset 28113, length 3):
  - Location: `string_literal`
  - Hex context: `63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f`
  - Context: `...
                "??? ?? ????? >>>???<<< ????? ?????? closure: {}",
  ...`
  - Expected: `نقل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 677, offset 28117, length 5):
  - Location: `string_literal`
  - Hex context: `6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `...             "??? ?? ????? ??? >>>?????<<< ?????? closure: {}",
        ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 677, offset 28123, length 6):
  - Location: `string_literal`
  - Hex context: `28 29 20 3e 3d 20 32 2c 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `...       "??? ?? ????? ??? ????? >>>??????<<< closure: {}",
               ...`
  - Expected: `متداخل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 32** (line 690, offset 28509, length 3):
  - Location: `string_literal`
  - Hex context: `20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_0"), " >>>???<<< ?? ????? ??? closure ?????");...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 33** (line 690, offset 28516, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29`
  - Context: `...ntains("w_closure_0"), "??? ?? >>>?????<<< ??? closure ?????");
        ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 690, offset 28522, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_0"), "??? ?? ????? >>>???<<< closure ?????");
        asse...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 35** (line 690, offset 28534, length 5):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 30 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...0"), "??? ?? ????? ??? closure >>>?????<<< ");
        assert!(ir.contai...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 36** (line 691, offset 28589, length 3):
  - Location: `string_literal`
  - Hex context: `22 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73`
  - Context: `...(ir.contains("w_closure_1"), " >>>???<<< ?? ????? ??? closure ?????");...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 37** (line 691, offset 28596, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 31 22 29`
  - Context: `...ntains("w_closure_1"), "??? ?? >>>?????<<< ??? closure ?????");
    }
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 38** (line 691, offset 28602, length 3):
  - Location: `string_literal`
  - Hex context: `61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 31 22 29 2c 20 22 3f 3f 3f`
  - Context: `...("w_closure_1"), "??? ?? ????? >>>???<<< closure ?????");
    }

   ...`
  - Expected: `نقل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 39** (line 691, offset 28614, length 5):
  - Location: `string_literal`
  - Hex context: `6f 6e 74 61 69 6e 73 28 22 77 5f 63 6c 6f 73 75 72 65 5f 31 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...1"), "??? ?? ????? ??? closure >>>?????<<< ");
    }

    /// ?????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_end_to_end_struct_literal_capture (line 696)

- Status: ANALYZED
- Total 0x3F bytes: 171
- Corrupted runs (3+): 33
- Confidence: H:9 M:7 L:17
- Repairability: Manual Required

  **Run 1** (line 699, offset 28871, length 4):
  - Location: `string_literal`
  - Hex context: `61 6c 5f 63 61 70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...ture() {
        let code = " >>>????<<< ???? { ???: ??? }
           ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 699, offset 28876, length 4):
  - Location: `string_literal`
  - Hex context: `70 74 75 72 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>????<<< { ???: ??? }
            ????...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 699, offset 28883, length 3):
  - Location: `string_literal`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `...e = "
            ???? ???? { >>>???<<< : ??? }
            ????? ? =...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 699, offset 28888, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f`
  - Context: `...
            ???? ???? { ???: >>>???<<< }
            ????? ? = 10
 ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 700, offset 28907, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 20 7b 20 3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20`
  - Context: `...???? ???? { ???: ??? } >>>?????<<< ? = 10
            ????? ? = ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 701, offset 28933, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 3f 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20`
  - Context: `...?? }
            ????? ? = 10 >>>?????<<< ? = || { ???? { ???: ? } }
  ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 701, offset 28948, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f`
  - Context: `...10
            ????? ? = || { >>>????<<< { ???: ? } }
        ";
    ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 701, offset 28955, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 7c 7c`
  - Context: `...         ????? ? = || { ???? { >>>???<<< : ? } }
        ";
        l...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 707, offset 29267, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 707, offset 29273, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 711, offset 29409, length 5):
  - Location: `comment`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 6e 61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20`
  - Context: `...analyze(&program);
        // >>>?????<<< ??? ???? ????? ??????
       ...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 711, offset 29415, length 3):
  - Location: `comment`
  - Hex context: `20 20 20 20 61 6e 61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20`
  - Context: `...e(&program);
        // ????? >>>???<<< ???? ????? ??????
        ass...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 711, offset 29419, length 4):
  - Location: `comment`
  - Hex context: `61 6e 61 6c 79 7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20`
  - Context: `...rogram);
        // ????? ??? >>>????<<< ????? ??????
        assert!(...`
  - Expected: `هيكل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 711, offset 29424, length 5):
  - Location: `comment`
  - Hex context: `7a 65 72 2e 61 6e 61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `...m);
        // ????? ??? ???? >>>?????<<< ??????
        assert!(analyz...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 711, offset 29430, length 6):
  - Location: `comment`
  - Hex context: `61 6c 79 7a 65 28 26 70 72 6f 67 72 61 6d 29 3b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f`
  - Context: `...       // ????? ??? ???? ????? >>>??????<<< assert!(analyzer.errors().is_e...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 712, offset 29485, length 5):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 712, offset 29491, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 714, offset 29540, length 5):
  - Location: `comment`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 3a 20 7b 3a 3f 7d 22 2c 20 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 29 3b 0d 0a 0d 0a 20`
  - Context: `...lyzer.errors());

        // >>>?????<<< ?? closure ??????? ?? ?????? ?...`
  - Expected: `هيكلة`
  - Confidence: 95.0%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 714, offset 29557, length 7):
  - Location: `comment`
  - Hex context: `6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...

        // ????? ?? closure >>>???????<<< ?? ?????? ?
        let mut f...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 714, offset 29568, length 6):
  - Location: `comment`
  - Hex context: `6f 72 73 28 29 29 3b 0d 0a 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 20 3f 3f 20 63 6c 6f 73 75 72 65 20 3f`
  - Context: `...// ????? ?? closure ??????? ?? >>>??????<<< ?
        let mut found_closu...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 723, offset 30142, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 63 61 70 74 75 72 65 73 2e 69 73 5f`
  - Context: `...ssert!(!captures.is_empty(), " >>>???<<< ?????? ????? ????? ???? ??? ??...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 723, offset 30146, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 63 61 70 74 75 72 65 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...rt!(!captures.is_empty(), "??? >>>??????<<< ????? ????? ???? ??? ?????");...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 723, offset 30153, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 63 61 70 74 75 72 65 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f`
  - Context: `...ptures.is_empty(), "??? ?????? >>>?????<<< ????? ???? ??? ?????");...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 24** (line 723, offset 30159, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 21 63 61 70 74 75 72 65 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f`
  - Context: `....is_empty(), "??? ?????? ????? >>>?????<<< ???? ??? ?????");
           ...`
  - Expected: `هيكلة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 25** (line 723, offset 30165, length 4):
  - Location: `string_literal`
  - Hex context: `72 74 21 28 21 63 61 70 74 75 72 65 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f`
  - Context: `...pty(), "??? ?????? ????? ????? >>>????<<< ??? ?????");
                ...`
  - Expected: `هيكل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 26** (line 723, offset 30170, length 3):
  - Location: `string_literal`
  - Hex context: `63 61 70 74 75 72 65 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `..., "??? ?????? ????? ????? ???? >>>???<<< ?????");
                    ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 27** (line 723, offset 30174, length 5):
  - Location: `string_literal`
  - Hex context: `75 72 65 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...?? ?????? ????? ????? ???? ??? >>>?????<<< ");
                         ...`
  - Expected: `هيكلة`
  - Confidence: 85.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 28** (line 725, offset 30365, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 63 61 70 74 75 72 65 64 5f 6e 61 6d 65 73 2e 63 6f 6e 74 61 69 6e`
  - Context: `...ptured_names.contains(&"?"), " >>>???<<< ?????? '?'? ??????????: {:?}",...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 29** (line 725, offset 30369, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 63 61 70 74 75 72 65 64 5f 6e 61 6d 65 73 2e 63 6f 6e 74 61 69 6e 73 28 26 22`
  - Context: `...red_names.contains(&"?"), "??? >>>??????<<< '?'? ??????????: {:?}", captur...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 30** (line 725, offset 30381, length 10):
  - Location: `string_literal`
  - Hex context: `21 28 63 61 70 74 75 72 65 64 5f 6e 61 6d 65 73 2e 63 6f 6e 74 61 69 6e 73 28 26 22 3f 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ntains(&"?"), "??? ?????? '?'? >>>??????????<<< : {:?}", captured_names);...`
  - Expected: `?`
  - Confidence: 0.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 31** (line 731, offset 30548, length 3):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 66 6f 75 6e 64 5f 63 6c 6f`
  - Context: `...    assert!(found_closure, "?? >>>???<<< ?????? ??? closure");
    }
...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 731, offset 30552, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 66 6f 75 6e 64 5f 63 6c 6f 73 75 72 65`
  - Context: `...assert!(found_closure, "?? ??? >>>??????<<< ??? closure");
    }

    /...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 33** (line 731, offset 30559, length 3):
  - Location: `string_literal`
  - Hex context: `20 7d 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 66 6f 75 6e 64 5f 63 6c 6f 73 75 72 65 2c 20 22 3f 3f 20 3f`
  - Context: `...(found_closure, "?? ??? ?????? >>>???<<< closure");
    }

    /// ?...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_for_loop_full_pipeline (line 1094)

- Status: ANALYZED
- Total 0x3F bytes: 88
- Corrupted runs (3+): 17
- Confidence: H:5 M:5 L:7
- Repairability: Manual Required

  **Run 1** (line 1097, offset 44035, length 4):
  - Location: `string_literal`
  - Hex context: `6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20`
  - Context: `...line() {
        let code = " >>>????<<< ??????() {
                ??...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 1097, offset 44040, length 6):
  - Location: `string_literal`
  - Hex context: `65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...let code = "
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1098, offset 44068, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = 0
                ??? ? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1099, offset 44097, length 3):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 0 >>>???<<< ? ?? 1 ??? 5 {
              ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1099, offset 44108, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... 0
                ??? ? ?? 1 >>>???<<< 5 {
                    ? = ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1108, offset 44482, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1108, offset 44488, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1112, offset 44660, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1112, offset 44666, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 1122, offset 45087, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1123, offset 45163, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1123, offset 45167, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1123, offset 45173, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `كامل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 14** (line 1132, offset 45460, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73`
  - Context: `...sert!(ir.contains("switch"), " >>>???<<< ?? ????? ??? switch ??????");...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 1132, offset 45467, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29`
  - Context: `...ir.contains("switch"), "??? ?? >>>?????<<< ??? switch ??????");
    }
...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1132, offset 45473, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f`
  - Context: `...tains("switch"), "??? ?? ????? >>>???<<< switch ??????");
    }

   ...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 1132, offset 45484, length 6):
  - Location: `string_literal`
  - Hex context: `21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...ch"), "??? ?? ????? ??? switch >>>??????<<< ");
    }

    #[test]
   ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_for_loop_nested (line 1562)

- Status: ANALYZED
- Total 0x3F bytes: 95
- Corrupted runs (3+): 17
- Confidence: H:3 M:6 L:8
- Repairability: Manual Required

  **Run 1** (line 1564, offset 60843, length 6):
  - Location: `comment`
  - Hex context: `65 73 74 5d 0d 0a 20 20 20 20 66 6e 20 74 65 73 74 5f 66 6f 72 5f 6c 6f 6f 70 5f 6e 65 73 74 65 64 28 29 20 7b 0d 0a 20`
  - Context: `...or_loop_nested() {
        // >>>??????<<< ????? ??? ???????
        let...`
  - Expected: `متداخل`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1564, offset 60850, length 5):
  - Location: `comment`
  - Hex context: `20 20 20 66 6e 20 74 65 73 74 5f 66 6f 72 5f 6c 6f 6f 70 5f 6e 65 73 74 65 64 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `..._nested() {
        // ?????? >>>?????<<< ??? ???????
        let sourc...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1564, offset 60856, length 3):
  - Location: `comment`
  - Hex context: `74 65 73 74 5f 66 6f 72 5f 6c 6f 6f 70 5f 6e 65 73 74 65 64 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f`
  - Context: `...d() {
        // ?????? ????? >>>???<<< ???????
        let source = ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1564, offset 60860, length 7):
  - Location: `comment`
  - Hex context: `5f 66 6f 72 5f 6c 6f 6f 70 5f 6e 65 73 74 65 64 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...{
        // ?????? ????? ??? >>>???????<<< let source = r#"
            ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1566, offset 60907, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1566, offset 60912, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `متداخل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1567, offset 60940, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = 0
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1568, offset 60969, length 5):
  - Location: `string_literal`
  - Hex context: `29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...{
                ????? ? = 0 >>>?????<<< ? = 0
                ????? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1569, offset 60998, length 5):
  - Location: `string_literal`
  - Hex context: `3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...0
                ????? ? = 0 >>>?????<<< ? = 0
                ??? ? ?...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1570, offset 61027, length 3):
  - Location: `string_literal`
  - Hex context: `3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...0
                ????? ? = 0 >>>???<<< ? ?? 1 ??? 3 {
              ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1570, offset 61038, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... 0
                ??? ? ?? 1 >>>???<<< 3 {
                    ??? ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1571, offset 61067, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3f 3f 20 31 20 3f 3f 3f 20 33 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? ?? 1 ??? 3 { >>>???<<< ? ?? 1 ??? 2 {
              ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1571, offset 61078, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 20 3f 3f 20 31 20 3f 3f 3f 20 33 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...                    ??? ? ?? 1 >>>???<<< 2 {
                        ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1578, offset 61262, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ??????? ?????????: {:?}...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 1578, offset 61266, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ??????? ?????????: {:?}", resu...`
  - Expected: `متداخل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 1578, offset 61273, length 7):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>???????<<< ?????????: {:?}", result.err()...`
  - Expected: `غير_امن`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1578, offset 61281, length 9):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...t.is_ok(), "??? ?????? ??????? >>>?????????<<< : {:?}", result.err());
    }...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_match_default_arm_full_pipeline (line 2090)

- Status: ANALYZED
- Total 0x3F bytes: 89
- Corrupted runs (3+): 18
- Confidence: H:2 M:7 L:9
- Repairability: Manual Required

  **Run 1** (line 2093, offset 79908, length 4):
  - Location: `string_literal`
  - Hex context: `70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...ne() {
        let code = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2093, offset 79913, length 6):
  - Location: `string_literal`
  - Hex context: `69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...t code = r#"
            ???? >>>??????<<< () {
                ?????? (...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 2094, offset 79941, length 6):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>??????<<< (99) {
                    1 ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2095, offset 79983, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 20 28 39 39 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    1 => { >>>????<<< ("????") }
                  ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2095, offset 79989, length 4):
  - Location: `other`
  - Hex context: `20 20 3f 3f 3f 3f 3f 3f 20 28 39 39 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 31 20 3d`
  - Context: `...                 1 => { ????(" >>>????<<< ") }
                    _ =>...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2096, offset 80026, length 4):
  - Location: `string_literal`
  - Hex context: `31 20 3d 3e 20 7b 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... }
                    _ => { >>>????<<< ("???????") }
               ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2096, offset 80032, length 7):
  - Location: `other`
  - Hex context: `20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 5f 20 3d`
  - Context: `...                 _ => { ????(" >>>???????<<< ") }
                }
     ...`
  - Expected: `افتراضي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 2104, offset 80380, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 2104, offset 80386, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 2108, offset 80558, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 2108, offset 80564, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `مطابقه`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 2118, offset 80985, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 2119, offset 81061, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 2119, offset 81065, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 2119, offset 81071, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `طابق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 2128, offset 81365, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73`
  - Context: `...sert!(ir.contains("switch"), " >>>???<<< ?? ????? IR ??? switch");
   ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 2128, offset 81372, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29`
  - Context: `...ir.contains("switch"), "??? ?? >>>?????<<< IR ??? switch");
    }
}

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 2128, offset 81381, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ns("switch"), "??? ?? ????? IR >>>???<<< switch");
    }
}

// Self...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_match_fat_arrow_full_pipeline (line 2047)

- Status: ANALYZED
- Total 0x3F bytes: 119
- Corrupted runs (3+): 25
- Confidence: H:2 M:7 L:16
- Repairability: Manual Required

  **Run 1** (line 2050, offset 78181, length 4):
  - Location: `string_literal`
  - Hex context: `70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...ne() {
        let code = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2050, offset 78186, length 6):
  - Location: `string_literal`
  - Hex context: `69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...t code = r#"
            ???? >>>??????<<< () {
                ?????? (...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 2051, offset 78214, length 6):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>??????<<< (2) {
                    1 =...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2052, offset 78255, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 20 28 32 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    1 => { >>>????<<< ("????") }
                  ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2052, offset 78261, length 4):
  - Location: `other`
  - Hex context: `20 20 20 3f 3f 3f 3f 3f 3f 20 28 32 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 31 20 3d`
  - Context: `...                 1 => { ????(" >>>????<<< ") }
                    2 =>...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2053, offset 78298, length 4):
  - Location: `string_literal`
  - Hex context: `31 20 3d 3e 20 7b 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... }
                    2 => { >>>????<<< ("?????") }
                 ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2053, offset 78304, length 5):
  - Location: `other`
  - Hex context: `20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 32 20 3d`
  - Context: `...                 2 => { ????(" >>>?????<<< ") }
                    _ =>...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 2054, offset 78342, length 4):
  - Location: `string_literal`
  - Hex context: `20 3d 3e 20 7b 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... }
                    _ => { >>>????<<< ("??? ?????") }
             ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 2054, offset 78348, length 3):
  - Location: `other`
  - Hex context: `3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 5f 20 3d`
  - Context: `...                 _ => { ????(" >>>???<<< ?????") }
                }
...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 2054, offset 78352, length 5):
  - Location: `other`
  - Hex context: `28 22 3f 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 5f 20 3d 3e 20 7b 20`
  - Context: `...              _ => { ????("??? >>>?????<<< ") }
                }
     ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 2062, offset 78698, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 2062, offset 78704, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 2066, offset 78876, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 2066, offset 78882, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `مطابقه`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 2076, offset 79303, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 2077, offset 79379, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 2077, offset 79383, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 2077, offset 79389, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `طابق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 2086, offset 79685, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73`
  - Context: `...sert!(ir.contains("switch"), " >>>???<<< ?? ????? IR ??? switch");
   ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 2086, offset 79692, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29`
  - Context: `...ir.contains("switch"), "??? ?? >>>?????<<< IR ??? switch");
        asse...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 2086, offset 79701, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ns("switch"), "??? ?? ????? IR >>>???<<< switch");
        assert!(ir....`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 2087, offset 79759, length 3):
  - Location: `string_literal`
  - Hex context: `63 68 22 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 72 69 6e`
  - Context: `...t!(ir.contains("print_str"), " >>>???<<< ?? ????? IR ??? print_str ????...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 2087, offset 79766, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 72 69 6e 74 5f 73 74 72 22 29`
  - Context: `...contains("print_str"), "??? ?? >>>?????<<< IR ??? print_str ???????");
 ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 2087, offset 79775, length 3):
  - Location: `string_literal`
  - Hex context: `73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 72 69 6e 74 5f 73 74 72 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..."print_str"), "??? ?? ????? IR >>>???<<< print_str ???????");
    }
...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 2087, offset 79789, length 7):
  - Location: `string_literal`
  - Hex context: `61 69 6e 73 28 22 70 72 69 6e 74 5f 73 74 72 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 49 52 20 3f 3f 3f 20`
  - Context: `..."??? ?? ????? IR ??? print_str >>>???????<<< ");
    }

    #[test]
   ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_match_pipe_syntax_full_pipeline (line 2004)

- Status: ANALYZED
- Total 0x3F bytes: 119
- Corrupted runs (3+): 25
- Confidence: H:2 M:7 L:16
- Repairability: Manual Required

  **Run 1** (line 2007, offset 76464, length 4):
  - Location: `string_literal`
  - Hex context: `70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...ne() {
        let code = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 2** (line 2007, offset 76469, length 6):
  - Location: `string_literal`
  - Hex context: `69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...t code = r#"
            ???? >>>??????<<< () {
                ?????? (...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 2008, offset 76497, length 6):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>??????<<< (1) {
                    |1|...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 2009, offset 76537, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 3f 20 28 31 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) {
                    |1| { >>>????<<< ("????") }
                  ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 2009, offset 76543, length 4):
  - Location: `other`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 3f 20 28 31 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7c 31`
  - Context: `...                  |1| { ????(" >>>????<<< ") }
                    |2| ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 2010, offset 76579, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 7c 31 7c 20 7b 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) }
                    |2| { >>>????<<< ("?????") }
                 ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 2010, offset 76585, length 5):
  - Location: `other`
  - Hex context: `7b 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7c 32`
  - Context: `...                  |2| { ????(" >>>?????<<< ") }
                    |_| ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 2011, offset 76622, length 4):
  - Location: `string_literal`
  - Hex context: `20 7c 32 7c 20 7b 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...) }
                    |_| { >>>????<<< ("??? ?????") }
             ...`
  - Expected: `طابق`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 2011, offset 76628, length 3):
  - Location: `other`
  - Hex context: `20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7c 5f`
  - Context: `...                  |_| { ????(" >>>???<<< ?????") }
                }
...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 2011, offset 76632, length 5):
  - Location: `other`
  - Hex context: `3f 28 22 3f 3f 3f 3f 3f 22 29 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7c 5f 7c 20 7b 20`
  - Context: `...               |_| { ????("??? >>>?????<<< ") }
                }
     ...`
  - Expected: `متغير`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 2019, offset 76978, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 2019, offset 76984, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 2023, offset 77156, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 2023, offset 77162, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `مطابقه`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 2033, offset 77583, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 2034, offset 77659, length 3):
  - Location: `string_literal`
  - Hex context: `72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f`
  - Context: `...!(!mir_functions.is_empty(), " >>>???<<< ????? ???? MIR");

        l...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 2034, offset 77663, length 5):
  - Location: `string_literal`
  - Hex context: `0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74`
  - Context: `...mir_functions.is_empty(), "??? >>>?????<<< ???? MIR");

        let ir ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 2034, offset 77669, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 21 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 69 73 5f 65 6d 70 74 79 28 29 2c 20 22`
  - Context: `...nctions.is_empty(), "??? ????? >>>????<<< MIR");

        let ir = gen...`
  - Expected: `طابق`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 2043, offset 77960, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73`
  - Context: `...sert!(ir.contains("switch"), " >>>???<<< ?? ????? IR ??? switch");
   ...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 2043, offset 77967, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29`
  - Context: `...ir.contains("switch"), "??? ?? >>>?????<<< IR ??? switch");
        asse...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 2043, offset 77976, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 73 77 69 74 63 68 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...ns("switch"), "??? ?? ????? IR >>>???<<< switch");
        assert!(ir....`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 2044, offset 78034, length 3):
  - Location: `string_literal`
  - Hex context: `63 68 22 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 72 69 6e`
  - Context: `...t!(ir.contains("print_str"), " >>>???<<< ?? ????? IR ??? print_str ????...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 2044, offset 78041, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 72 69 6e 74 5f 73 74 72 22 29`
  - Context: `...contains("print_str"), "??? ?? >>>?????<<< IR ??? print_str ???????");
 ...`
  - Expected: `متغير`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 2044, offset 78050, length 3):
  - Location: `string_literal`
  - Hex context: `73 73 65 72 74 21 28 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 70 72 69 6e 74 5f 73 74 72 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `..."print_str"), "??? ?? ????? IR >>>???<<< print_str ???????");
    }
...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 25** (line 2044, offset 78064, length 7):
  - Location: `string_literal`
  - Hex context: `61 69 6e 73 28 22 70 72 69 6e 74 5f 73 74 72 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 49 52 20 3f 3f 3f 20`
  - Context: `..."??? ?? ????? IR ??? print_str >>>???????<<< ");
    }

    #[test]
   ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

### test_null_expression (line 217)

- Status: NO_3PLUS_RUNS
- Total 0x3F bytes: 1
- No runs of 3+ consecutive 0x3F (only short/? operator runs)

### test_text_processor_basic_strings (line 1601)

- Status: ANALYZED
- Total 0x3F bytes: 126
- Corrupted runs (3+): 23
- Confidence: H:0 M:7 L:16
- Repairability: Manual Required

  **Run 1** (line 1603, offset 61977, length 6):
  - Location: `comment`
  - Hex context: `74 65 73 74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 62 61 73 69 63 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20`
  - Context: `..._basic_strings() {
        // >>>??????<<< ???????? ???????? ??? ??????
...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1603, offset 61984, length 8):
  - Location: `comment`
  - Hex context: `78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 62 61 73 69 63 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...strings() {
        // ?????? >>>????????<<< ???????? ??? ??????
        l...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1603, offset 61993, length 8):
  - Location: `comment`
  - Hex context: `73 6f 72 5f 62 61 73 69 63 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f`
  - Context: `... {
        // ?????? ???????? >>>????????<<< ??? ??????
        let source...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1603, offset 62002, length 3):
  - Location: `comment`
  - Hex context: `5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f`
  - Context: `...   // ?????? ???????? ???????? >>>???<<< ??????
        let source = r...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1603, offset 62006, length 6):
  - Location: `comment`
  - Hex context: `69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `.../ ?????? ???????? ???????? ??? >>>??????<<< let source = r#"
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1605, offset 62052, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>?????<<< ? = "????? ??? ?? ??? ?????"
...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1605, offset 62063, length 5):
  - Location: `other`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...= r#"
            ????? ? = " >>>?????<<< ??? ?? ??? ?????"
           ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1605, offset 62069, length 3):
  - Location: `other`
  - Hex context: `20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f`
  - Context: `...
            ????? ? = "????? >>>???<<< ?? ??? ?????"
            ???...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1605, offset 62076, length 3):
  - Location: `other`
  - Hex context: `73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f`
  - Context: `...       ????? ? = "????? ??? ?? >>>???<<< ?????"
            ????(?)
 ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 10** (line 1605, offset 62080, length 5):
  - Location: `other`
  - Hex context: `63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 20 3f`
  - Context: `...   ????? ? = "????? ??? ?? ??? >>>?????<<< "
            ????(?)
      ...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1606, offset 62100, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 22 0d 0a 20 20`
  - Context: `...? ? = "????? ??? ?? ??? ?????" >>>????<<< (?)
            ????? ?1 = "?...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1607, offset 62121, length 5):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 20 3f 3f 3f 20 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 29 0d 0a 20 20`
  - Context: `...?? ?????"
            ????(?) >>>?????<<< ?1 = "??????"
            ???...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1607, offset 62133, length 6):
  - Location: `other`
  - Hex context: `3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `...?(?)
            ????? ?1 = " >>>??????<<< "
            ????? ?2 = "???...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1608, offset 62154, length 5):
  - Location: `string_literal`
  - Hex context: `28 3f 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 22 3f 3f 3f 3f 3f 3f 22 0d 0a 20 20`
  - Context: `...           ????? ?1 = "??????" >>>?????<<< ?2 = "?????"
            ????...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1608, offset 62166, length 5):
  - Location: `other`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 22 3f 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f`
  - Context: `...???"
            ????? ?2 = " >>>?????<<< "
            ????? ???? = ?1...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1609, offset 62186, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20`
  - Context: `...            ????? ?2 = "?????" >>>?????<<< ???? = ?1 + ?2
            ??...`
  - Expected: `أساسي`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1609, offset 62192, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 32 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...2 = "?????"
            ????? >>>????<<< = ?1 + ?2
            ????(??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 18** (line 1610, offset 62220, length 4):
  - Location: `string_literal`
  - Hex context: `3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 3f 31 20 2b 20 3f 32 0d 0a 20 20`
  - Context: `...          ????? ???? = ?1 + ?2 >>>????<<< (????)
        "#;
        l...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1610, offset 62225, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3d 20 3f 31 20 2b 20 3f 32 0d 0a 20 20 20 20 20 20 20`
  - Context: `...? = ?1 + ?2
            ????( >>>????<<< )
        "#;
        let re...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1613, offset 62315, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ????????: {:?}",...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 21** (line 1613, offset 62319, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ????????: {:?}", result...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1613, offset 62326, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ????????: {:?}", result.err())...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 23** (line 1613, offset 62333, length 8):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...lt.is_ok(), "??? ?????? ?????? >>>????????<<< : {:?}", result.err());
    }...`
  - Expected: `اختبارات`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_text_processor_count_loop (line 1632)

- Status: ANALYZED
- Total 0x3F bytes: 122
- Corrupted runs (3+): 24
- Confidence: H:1 M:10 L:13
- Repairability: Manual Required

  **Run 1** (line 1634, offset 62921, length 6):
  - Location: `comment`
  - Hex context: `66 6e 20 74 65 73 74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 63 6f 75 6e 74 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20`
  - Context: `...sor_count_loop() {
        // >>>??????<<< ?? ?????? ???????? ???? ???
 ...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1634, offset 62931, length 6):
  - Location: `comment`
  - Hex context: `78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 63 6f 75 6e 74 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20`
  - Context: `...loop() {
        // ?????? ?? >>>??????<<< ???????? ???? ???
        let...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1634, offset 62938, length 8):
  - Location: `comment`
  - Hex context: `65 73 73 6f 72 5f 63 6f 75 6e 74 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...{
        // ?????? ?? ?????? >>>????????<<< ???? ???
        let source =...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1634, offset 62947, length 4):
  - Location: `comment`
  - Hex context: `6e 74 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 3f`
  - Context: `...  // ?????? ?? ?????? ???????? >>>????<<< ???
        let source = r#"...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1634, offset 62952, length 3):
  - Location: `comment`
  - Hex context: `6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...?????? ?? ?????? ???????? ???? >>>???<<< let source = r#"
            ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1636, offset 62995, length 4):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 3f 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `... ???
        let source = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1636, offset 63000, length 6):
  - Location: `string_literal`
  - Hex context: `3f 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1637, offset 63028, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = "?????"
                ?...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1637, offset 63039, length 5):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...{
                ????? ? = " >>>?????<<< "
                ????? ???_?...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1638, offset 63063, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = "?????" >>>?????<<< ???_?????? = 0
              ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1638, offset 63069, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `..."?????"
                ????? >>>???<<< _?????? = 0
                ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1638, offset 63073, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?"
                ????? ???_ >>>??????<<< = 0
                ??? ? ?? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1639, offset 63101, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ???_?????? = 0 >>>???<<< ? ?? 1 ??? 6 {
              ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1639, offset 63112, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 20 3f 3f 3f 5f 3f 3f 3f 3f 3f 3f 20 3d 20 30 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `... 0
                ??? ? ?? 1 >>>???<<< 6 {
                    ???_?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1640, offset 63141, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3f 3f 20 31 20 3f 3f 3f 20 36 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? ?? 1 ??? 6 { >>>???<<< _?????? = ???_?????? + 1
    ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1640, offset 63145, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 20 3f 20 3f 3f 20 31 20 3f 3f 3f 20 36 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... 6 {
                    ???_ >>>??????<<< = ???_?????? + 1
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1640, offset 63154, length 3):
  - Location: `string_literal`
  - Hex context: `20 3f 20 3f 3f 20 31 20 3f 3f 3f 20 36 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f`
  - Context: `...                  ???_?????? = >>>???<<< _?????? + 1
                }...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1640, offset 63158, length 6):
  - Location: `string_literal`
  - Hex context: `3f 20 31 20 3f 3f 3f 20 36 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 5f 3f 3f 3f`
  - Context: `...             ???_?????? = ???_ >>>??????<<< + 1
                }
      ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1642, offset 63205, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 5f 3f 3f 3f 3f 3f 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `..._?????? + 1
                } >>>????<<< (???_??????)
            }
 ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1642, offset 63210, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...      }
                ????( >>>???<<< _??????)
            }
     ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 21** (line 1642, offset 63214, length 6):
  - Location: `string_literal`
  - Hex context: `20 2b 20 31 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...  }
                ????(???_ >>>??????<<< )
            }
        "#;...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1646, offset 63321, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?? ??????: {:?}", resul...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 23** (line 1646, offset 63325, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?? ??????: {:?}", result.err()...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 24** (line 1646, offset 63335, length 6):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20`
  - Context: `...result.is_ok(), "??? ?????? ?? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_text_processor_for_range_loop (line 1698)

- Status: ANALYZED
- Total 0x3F bytes: 110
- Corrupted runs (3+): 20
- Confidence: H:1 M:7 L:12
- Repairability: Manual Required

  **Run 1** (line 1700, offset 64891, length 6):
  - Location: `comment`
  - Hex context: `65 73 74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 66 6f 72 5f 72 61 6e 67 65 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20`
  - Context: `...for_range_loop() {
        // >>>??????<<< ???? ??? ?? ?? (?????? ????? ?...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1700, offset 64898, length 4):
  - Location: `comment`
  - Hex context: `74 5f 70 72 6f 63 65 73 73 6f 72 5f 66 6f 72 5f 72 61 6e 67 65 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ge_loop() {
        // ?????? >>>????<<< ??? ?? ?? (?????? ????? ??????...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1700, offset 64903, length 3):
  - Location: `comment`
  - Hex context: `63 65 73 73 6f 72 5f 66 6f 72 5f 72 61 6e 67 65 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f`
  - Context: `...op() {
        // ?????? ???? >>>???<<< ?? ?? (?????? ????? ??????)
 ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1700, offset 64914, length 6):
  - Location: `comment`
  - Hex context: `72 61 6e 67 65 5f 6c 6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f`
  - Context: `...    // ?????? ???? ??? ?? ?? ( >>>??????<<< ????? ??????)
        let sou...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1700, offset 64921, length 5):
  - Location: `comment`
  - Hex context: `6f 6f 70 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f`
  - Context: `... ?????? ???? ??? ?? ?? (?????? >>>?????<<< ??????)
        let source = ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1700, offset 64927, length 6):
  - Location: `comment`
  - Hex context: `7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f 3f 3f 20 3f 3f 20 3f 3f 20 28 3f 3f 3f`
  - Context: `...? ???? ??? ?? ?? (?????? ????? >>>??????<<< )
        let source = r#"
 ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1702, offset 64974, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...???)
        let source = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 8** (line 1702, offset 64979, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 29 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1703, offset 65007, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = ""
                ??? ? ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1704, offset 65037, length 3):
  - Location: `string_literal`
  - Hex context: `20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 22 0d 0a 20 20 20 20 20 20`
  - Context: `...
                ????? ? = "" >>>???<<< ? ?? 1 ??? 5 {
              ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1704, offset 65048, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...""
                ??? ? ?? 1 >>>???<<< 5 {
                    ??? ?...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1705, offset 65077, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3f 3f 20 31 20 3f 3f 3f 20 35 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? ?? 1 ??? 5 { >>>???<<< ? == 1 {
                    ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1707, offset 65146, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 22 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? = "?"
                    } >>>????<<< ??? ? == 2 {
                ...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1707, offset 65151, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 22 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?"
                    } ???? >>>???<<< ? == 2 {
                    ...`
  - Expected: `كرر`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1709, offset 65220, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 20 3d 20 22 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...? = "?"
                    } >>>????<<< {
                        ? =...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1713, offset 65319, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20`
  - Context: `...}
                } >>>????<<< (?)
            }
        "#...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1717, offset 65426, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ?? ??????: {:?}"...`
  - Expected: `كرر`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 18** (line 1717, offset 65430, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ?? ??????: {:?}", resul...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1717, offset 65437, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ?? ??????: {:?}", result.err()...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1717, offset 65447, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...is_ok(), "??? ?????? ?????? ?? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_text_processor_full_pipeline (line 1720)

- Status: ANALYZED
- Total 0x3F bytes: 177
- Corrupted runs (3+): 35
- Confidence: H:8 M:21 L:6
- Repairability: Manual Required

  **Run 1** (line 1722, offset 65557, length 6):
  - Location: `comment`
  - Hex context: `74 65 73 74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20`
  - Context: `..._full_pipeline() {
        // >>>??????<<< ?????? ?????? (MIR + IR) ?????...`
  - Expected: `اختبار`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1722, offset 65564, length 6):
  - Location: `comment`
  - Hex context: `78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...ipeline() {
        // ?????? >>>??????<<< ?????? (MIR + IR) ?????? ?????...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1722, offset 65571, length 6):
  - Location: `comment`
  - Hex context: `65 73 73 6f 72 5f 66 75 6c 6c 5f 70 69 70 65 6c 69 6e 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f`
  - Context: `...() {
        // ?????? ?????? >>>??????<<< (MIR + IR) ?????? ??????
    ...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1722, offset 65589, length 6):
  - Location: `comment`
  - Hex context: `65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 28`
  - Context: `...????? ?????? ?????? (MIR + IR) >>>??????<<< ??????
        let code = r#"...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1722, offset 65596, length 6):
  - Location: `comment`
  - Hex context: `20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 28 4d 49 52 20 2b 20 49`
  - Context: `...????? ?????? (MIR + IR) ?????? >>>??????<<< let code = r#"
            ??...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1724, offset 65640, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...??????
        let code = r#" >>>????<<< ?????(???: ??) -> ?? {
      ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1724, offset 65645, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...t code = r#"
            ???? >>>?????<<< (???: ??) -> ?? {
           ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1724, offset 65651, length 3):
  - Location: `string_literal`
  - Hex context: `3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 63 6f 64 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...= r#"
            ???? ?????( >>>???<<< : ??) -> ?? {
               ...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 9** (line 1725, offset 65685, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 20 2d 3e 20 3f 3f 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ?????(???: ??) -> ?? { >>>????<<< "????? " + ???
            }...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1725, offset 65691, length 5):
  - Location: `other`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 20 2d 3e 20 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...> ?? {
                ???? " >>>?????<<< " + ???
            }
      ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1725, offset 65701, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 29 20 2d 3e 20 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 22`
  - Context: `...               ???? "????? " + >>>???<<< }
            ???? ??????() {...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1727, offset 65733, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 3f 3f 3f 3f 20 22 3f 3f 3f 3f 3f 20 22 20 2b 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `... "????? " + ???
            } >>>????<<< ??????() {
                ??...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 13** (line 1727, offset 65738, length 6):
  - Location: `string_literal`
  - Hex context: `3f 20 22 3f 3f 3f 3f 3f 20 22 20 2b 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ??...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 14** (line 1728, offset 65766, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ????? = ?????("?????")
      ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 15** (line 1728, offset 65772, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...???() {
                ????? >>>?????<<< = ?????("?????")
            ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 16** (line 1728, offset 65780, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f`
  - Context: `...
                ????? ????? = >>>?????<<< ("?????")
                ???...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 17** (line 1728, offset 65787, length 5):
  - Location: `other`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...         ????? ????? = ?????(" >>>?????<<< ")
                ????(?????...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 18** (line 1729, offset 65812, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ????? = ?????("?????") >>>????<<< (?????)
            }
      ...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 19** (line 1729, offset 65817, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?????")
                ????( >>>?????<<< )
            }
        "#;...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 20** (line 1736, offset 66141, length 5):
  - Location: `string_literal`
  - Hex context: `28 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...(parser.errors().is_empty(), " >>>?????<<< ?????: {:?}", parser.errors())...`
  - Expected: `معالج`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 21** (line 1736, offset 66147, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 70 61 72 73 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>?????<<< : {:?}", parser.errors());

...`
  - Expected: `معالج`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 22** (line 1740, offset 66319, length 5):
  - Location: `string_literal`
  - Hex context: `3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f`
  - Context: `...nalyzer.errors().is_empty(), " >>>?????<<< ??????: {:?}", analyzer.errors...`
  - Expected: `معالج`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 23** (line 1740, offset 66325, length 6):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 61 73 73 65 72 74 21 28 61 6e 61 6c 79 7a 65 72 2e 65 72 72 6f 72 73 28 29 2e 69 73 5f 65 6d 70 74 79 28`
  - Context: `...er.errors().is_empty(), "????? >>>??????<<< : {:?}", analyzer.errors());
...`
  - Expected: `اختبار`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 24** (line 1750, offset 66746, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 65 72 72 6f 72 73 2e 69 73 5f`
  - Context: `...sert!(mir_errors.is_empty(), " >>>?????<<< MIR: {:?}", mir_errors);
    ...`
  - Expected: `معالج`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 25** (line 1751, offset 66821, length 3):
  - Location: `string_literal`
  - Hex context: `6f 72 73 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e`
  - Context: `...t!(mir_functions.len() >= 2, " >>>???<<< ?? ????? ??? ????? ??????: {}"...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 26** (line 1751, offset 66828, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32`
  - Context: `..._functions.len() >= 2, "??? ?? >>>?????<<< ??? ????? ??????: {}", mir_fun...`
  - Expected: `معالج`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 27** (line 1751, offset 66834, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 61 73 73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f`
  - Context: `...ions.len() >= 2, "??? ?? ????? >>>???<<< ????? ??????: {}", mir_functio...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 28** (line 1751, offset 66838, length 5):
  - Location: `string_literal`
  - Hex context: `73 65 72 74 21 28 6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20`
  - Context: `....len() >= 2, "??? ?? ????? ??? >>>?????<<< ??????: {}", mir_functions.len...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 29** (line 1751, offset 66844, length 6):
  - Location: `string_literal`
  - Hex context: `6d 69 72 5f 66 75 6e 63 74 69 6f 6e 73 2e 6c 65 6e 28 29 20 3e 3d 20 32 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20`
  - Context: `... >= 2, "??? ?? ????? ??? ????? >>>??????<<< : {}", mir_functions.len());
...`
  - Expected: `اختبار`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 30** (line 1760, offset 67152, length 5):
  - Location: `string_literal`
  - Hex context: `74 79 70 65 73 2c 0d 0a 20 20 20 20 20 20 20 20 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 69 72 2e 63`
  - Context: `...        assert!(ir.contains("@ >>>?????<<< ") || ir.contains("@shahin_"),...`
  - Expected: `معالج`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 31** (line 1760, offset 67189, length 3):
  - Location: `string_literal`
  - Hex context: `72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 3f 3f 3f 3f 3f 22 29 20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68`
  - Context: `... || ir.contains("@shahin_"), " >>>???<<< ?? ????? IR ??? ???? ?????");...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 32** (line 1760, offset 67196, length 5):
  - Location: `string_literal`
  - Hex context: `69 6e 73 28 22 40 3f 3f 3f 3f 3f 22 29 20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29`
  - Context: `....contains("@shahin_"), "??? ?? >>>?????<<< IR ??? ???? ?????");
    }
...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 33** (line 1760, offset 67205, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 22 29 20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...("@shahin_"), "??? ?? ????? IR >>>???<<< ???? ?????");
    }

    //...`
  - Expected: `عام`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 34** (line 1760, offset 67209, length 4):
  - Location: `string_literal`
  - Hex context: `20 7c 7c 20 69 72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f`
  - Context: `...hahin_"), "??? ?? ????? IR ??? >>>????<<< ?????");
    }

    // ====...`
  - Expected: `كامل`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 35** (line 1760, offset 67214, length 5):
  - Location: `string_literal`
  - Hex context: `72 2e 63 6f 6e 74 61 69 6e 73 28 22 40 73 68 61 68 69 6e 5f 22 29 2c 20 22 3f 3f 3f 20 3f 3f 20 3f 3f 3f 3f 3f 20 49 52`
  - Context: `..._"), "??? ?? ????? IR ??? ???? >>>?????<<< ");
    }

    // ====== ??...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_text_processor_if_string (line 1666)

- Status: ANALYZED
- Total 0x3F bytes: 111
- Corrupted runs (3+): 20
- Confidence: H:1 M:5 L:14
- Repairability: Manual Required

  **Run 1** (line 1668, offset 63924, length 6):
  - Location: `comment`
  - Hex context: `20 66 6e 20 74 65 73 74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 69 66 5f 73 74 72 69 6e 67 28 29 20 7b 0d 0a 20`
  - Context: `...ssor_if_string() {
        // >>>??????<<< ??????? ?????? ?? ??????
    ...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1668, offset 63931, length 7):
  - Location: `comment`
  - Hex context: `74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 69 66 5f 73 74 72 69 6e 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `..._string() {
        // ?????? >>>???????<<< ?????? ?? ??????
        let ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1668, offset 63939, length 6):
  - Location: `comment`
  - Hex context: `72 6f 63 65 73 73 6f 72 5f 69 66 5f 73 74 72 69 6e 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `...) {
        // ?????? ??????? >>>??????<<< ?? ??????
        let source ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1668, offset 63949, length 6):
  - Location: `comment`
  - Hex context: `66 5f 73 74 72 69 6e 67 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 3f 20`
  - Context: `...   // ?????? ??????? ?????? ?? >>>??????<<< let source = r#"
            ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 5** (line 1670, offset 63995, length 4):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 20 3f 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1670, offset 64000, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1671, offset 64028, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = "?????"
                ?...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1671, offset 64039, length 5):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...{
                ????? ? = " >>>?????<<< "
                ????? ? = "...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1672, offset 64063, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = "?????" >>>?????<<< ? = "?????"
                ?...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1672, offset 64074, length 5):
  - Location: `other`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `..."
                ????? ? = " >>>?????<<< "
                ??? ? == ? ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 11** (line 1673, offset 64098, length 3):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 3f 3f 3f 3f 3f 22 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = "?????" >>>???<<< ? == ? {
                    ...`
  - Expected: `اذا`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 12** (line 1674, offset 64132, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3d 3d 20 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...??? ? == ? { >>>????<<< ("????????")
                ...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1674, offset 64138, length 8):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 3f 3f 3f 20 3f 20 3d 3d 20 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>????????<<< ")
                } ???? {...`
  - Expected: `اختبارات`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1675, offset 64168, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `..."????????")
                } >>>????<<< {
                    ????("?...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 15** (line 1676, offset 64196, length 4):
  - Location: `string_literal`
  - Hex context: `22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...")
                } ???? { >>>????<<< ("???????")
                }...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 16** (line 1676, offset 64202, length 7):
  - Location: `other`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 7d 20 3f 3f 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `... {
                    ????(" >>>???????<<< ")
                }
       ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 17** (line 1681, offset 64330, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ???? ??????: {:?}", res...`
  - Expected: `اذا`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 18** (line 1681, offset 64334, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ???? ??????: {:?}", result.err...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 19** (line 1681, offset 64341, length 4):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>????<<< ??????: {:?}", result.err());...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 20** (line 1681, offset 64346, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...sult.is_ok(), "??? ?????? ???? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_text_processor_nested_funcs_with_strings (line 1684)

- Status: ANALYZED
- Total 0x3F bytes: 88
- Corrupted runs (3+): 13
- Confidence: H:4 M:7 L:2
- Repairability: Manual Required

  **Run 1** (line 1686, offset 64468, length 6):
  - Location: `comment`
  - Hex context: `6f 63 65 73 73 6f 72 5f 6e 65 73 74 65 64 5f 66 75 6e 63 73 5f 77 69 74 68 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20`
  - Context: `...s_with_strings() {
        // >>>??????<<< ???? ??????? ?? ????
        ...`
  - Expected: `متداخل`
  - Confidence: 98.0%
  - Type: E1
  - Repairability: Automatic

  **Run 2** (line 1686, offset 64475, length 4):
  - Location: `comment`
  - Hex context: `5f 6e 65 73 74 65 64 5f 66 75 6e 63 73 5f 77 69 74 68 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...strings() {
        // ?????? >>>????<<< ??????? ?? ????
        let s...`
  - Expected: `دالة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 3** (line 1686, offset 64480, length 7):
  - Location: `comment`
  - Hex context: `65 64 5f 66 75 6e 63 73 5f 77 69 74 68 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f`
  - Context: `...gs() {
        // ?????? ???? >>>???????<<< ?? ????
        let source = ...`
  - Expected: `غير_امن`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 4** (line 1686, offset 64491, length 4):
  - Location: `comment`
  - Hex context: `74 68 5f 73 74 72 69 6e 67 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f`
  - Context: `...     // ?????? ???? ??????? ?? >>>????<<< let source = r#"
            ...`
  - Expected: `دالة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1688, offset 64535, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 20 3f 3f 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ??(?, ?) {
                ??...`
  - Expected: `دالة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 6** (line 1689, offset 64568, length 4):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 28 3f 2c 20 3f 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??(?, ?) { >>>????<<< ? + ?
            }
        ...`
  - Expected: `دالة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 7** (line 1691, offset 64607, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 20 2b 20 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `...???? ? + ?
            } >>>?????<<< ?1 = ??("?", "?")
           ...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1692, offset 64644, length 5):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 31 20 3d 20 3f 3f 28 22 3f 22 2c 20 22 3f 22 29 0d 0a 20 20`
  - Context: `...????? ?1 = ??("?", "?") >>>?????<<< ?2 = ??(?1, "?")
        "#;...`
  - Expected: `معالج`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1695, offset 64751, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ????????? ?? ???...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 1695, offset 64755, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ????????? ?? ????: {:?}...`
  - Expected: `متداخل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 1695, offset 64762, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ????????? ?? ????: {:?}", resu...`
  - Expected: `متداخل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1695, offset 64769, length 9):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...lt.is_ok(), "??? ?????? ?????? >>>?????????<<< ?? ????: {:?}", result.err());...`
  - Expected: `يحتوي_على`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1695, offset 64782, length 4):
  - Location: `string_literal`
  - Hex context: `21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f`
  - Context: `...??? ?????? ?????? ????????? ?? >>>????<<< : {:?}", result.err());
    }...`
  - Expected: `دالة`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

### test_text_processor_string_functions (line 1616)

- Status: ANALYZED
- Total 0x3F bytes: 110
- Corrupted runs (3+): 23
- Confidence: H:19 M:0 L:4
- Repairability: Manual Required

  **Run 1** (line 1618, offset 62448, length 6):
  - Location: `comment`
  - Hex context: `74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 73 74 72 69 6e 67 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20`
  - Context: `...ring_functions() {
        // >>>??????<<< ???? ???? ????? ????
        ...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1618, offset 62455, length 4):
  - Location: `comment`
  - Hex context: `70 72 6f 63 65 73 73 6f 72 5f 73 74 72 69 6e 67 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...nctions() {
        // ?????? >>>????<<< ???? ????? ????
        let s...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 3** (line 1618, offset 62460, length 4):
  - Location: `comment`
  - Hex context: `73 73 6f 72 5f 73 74 72 69 6e 67 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f`
  - Context: `...ns() {
        // ?????? ???? >>>????<<< ????? ????
        let source...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 4** (line 1618, offset 62465, length 5):
  - Location: `comment`
  - Hex context: `73 74 72 69 6e 67 5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...{
        // ?????? ???? ???? >>>?????<<< ????
        let source = r#"...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 5** (line 1618, offset 62471, length 4):
  - Location: `comment`
  - Hex context: `5f 66 75 6e 63 74 69 6f 6e 73 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 20 3f`
  - Context: `...     // ?????? ???? ???? ????? >>>????<<< let source = r#"
            ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 6** (line 1620, offset 62515, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ?????(???: ??) -> ?? {
      ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 7** (line 1620, offset 62520, length 5):
  - Location: `string_literal`
  - Hex context: `20 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>?????<<< (???: ??) -> ?? {
           ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 8** (line 1620, offset 62526, length 3):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f`
  - Context: `...= r#"
            ???? ?????( >>>???<<< : ??) -> ?? {
               ...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 9** (line 1621, offset 62560, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 20 2d 3e 20 3f 3f 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...???? ?????(???: ??) -> ?? { >>>????<<< "????? " + ???
            }...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 10** (line 1621, offset 62566, length 5):
  - Location: `other`
  - Hex context: `3f 3f 3f 20 3f 3f 3f 3f 3f 28 3f 3f 3f 3a 20 3f 3f 29 20 2d 3e 20 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...> ?? {
                ???? " >>>?????<<< " + ???
            }
      ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 11** (line 1621, offset 62576, length 3):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3a 20 3f 3f 29 20 2d 3e 20 3f 3f 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 22`
  - Context: `...               ???? "????? " + >>>???<<< }
            ???? ??????() {...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 12** (line 1623, offset 62608, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 3f 3f 3f 3f 20 22 3f 3f 3f 3f 3f 20 22 20 2b 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20`
  - Context: `... "????? " + ???
            } >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 13** (line 1623, offset 62613, length 6):
  - Location: `string_literal`
  - Hex context: `3f 20 22 3f 3f 3f 3f 3f 20 22 20 2b 20 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 7d 0d 0a 20 20 20 20 20 20 20`
  - Context: `...           }
            ???? >>>??????<<< () {
                ????? ??...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1624, offset 62641, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 7d 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `...}
            ???? ??????() { >>>?????<<< ????? = ?????("?????")
      ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 15** (line 1624, offset 62647, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...???() {
                ????? >>>?????<<< = ?????("?????")
            ...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 16** (line 1624, offset 62655, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f`
  - Context: `...
                ????? ????? = >>>?????<<< ("?????")
                ???...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 17** (line 1624, offset 62662, length 5):
  - Location: `other`
  - Hex context: `20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f`
  - Context: `...         ????? ????? = ?????(" >>>?????<<< ")
                ????(?????...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 18** (line 1625, offset 62687, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 3f 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ????? = ?????("?????") >>>????<<< (?????)
            }
      ...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 19** (line 1625, offset 62692, length 5):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 20 3d 20 3f 3f 3f 3f 3f 28 22 3f 3f 3f 3f 3f 22 29 0d 0a 20 20 20 20 20 20 20 20 20 20 20`
  - Context: `...?????")
                ????( >>>?????<<< )
            }
        "#;...`
  - Expected: `وظيفة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 20** (line 1629, offset 62798, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ???? ??????: {:?}", res...`
  - Expected: `عمل`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 21** (line 1629, offset 62802, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ???? ??????: {:?}", result.err...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 22** (line 1629, offset 62809, length 4):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>????<<< ??????: {:?}", result.err());...`
  - Expected: `دالة`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic

  **Run 23** (line 1629, offset 62814, length 6):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f`
  - Context: `...sult.is_ok(), "??? ?????? ???? >>>??????<<< : {:?}", result.err());
    }...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

### test_text_processor_string_while (line 1649)

- Status: ANALYZED
- Total 0x3F bytes: 80
- Corrupted runs (3+): 14
- Confidence: H:1 M:5 L:8
- Repairability: Manual Required

  **Run 1** (line 1651, offset 63444, length 6):
  - Location: `comment`
  - Hex context: `20 74 65 73 74 5f 74 65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 73 74 72 69 6e 67 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20`
  - Context: `...r_string_while() {
        // >>>??????<<< ???? ?? ????? ?????
        l...`
  - Expected: `استورد`
  - Confidence: 63.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 2** (line 1651, offset 63451, length 4):
  - Location: `comment`
  - Hex context: `65 78 74 5f 70 72 6f 63 65 73 73 6f 72 5f 73 74 72 69 6e 67 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20`
  - Context: `...g_while() {
        // ?????? >>>????<<< ?? ????? ?????
        let so...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 3** (line 1651, offset 63459, length 5):
  - Location: `comment`
  - Hex context: `65 73 73 6f 72 5f 73 74 72 69 6e 67 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f`
  - Context: `...) {
        // ?????? ???? ?? >>>?????<<< ?????
        let source = r#...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 4** (line 1651, offset 63465, length 5):
  - Location: `comment`
  - Hex context: `73 74 72 69 6e 67 5f 77 68 69 6c 65 28 29 20 7b 0d 0a 20 20 20 20 20 20 20 20 2f 2f 20 3f 3f 3f 3f 3f 3f 20 3f 3f 3f 3f`
  - Context: `...       // ?????? ???? ?? ????? >>>?????<<< let source = r#"
            ...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 5** (line 1653, offset 63510, length 4):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 20 3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20`
  - Context: `...????
        let source = r#" >>>????<<< ??????() {
                ??...`
  - Expected: `دالة`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 6** (line 1653, offset 63515, length 6):
  - Location: `string_literal`
  - Hex context: `3f 3f 3f 3f 3f 0d 0a 20 20 20 20 20 20 20 20 6c 65 74 20 73 6f 75 72 63 65 20 3d 20 72 23 22 0d 0a 20 20 20 20 20 20 20`
  - Context: `...source = r#"
            ???? >>>??????<<< () {
                ????? ? ...`
  - Expected: `استورد`
  - Confidence: 53.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 7** (line 1654, offset 63543, length 5):
  - Location: `string_literal`
  - Hex context: `72 23 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 28 29 20 7b 0d 0a 20 20 20 20 20 20`
  - Context: `..."
            ???? ??????() { >>>?????<<< ? = "abc"
                ???...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 8** (line 1655, offset 63576, length 5):
  - Location: `string_literal`
  - Hex context: `0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 22 61 62 63 22 0d 0a 20 20 20 20 20 20`
  - Context: `...????? ? = "abc" >>>?????<<< ? = 1
                ????? ?...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 9** (line 1656, offset 63605, length 5):
  - Location: `string_literal`
  - Hex context: `62 63 22 0d 0a 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3d 20 31 0d 0a 20 20 20 20 20 20`
  - Context: `..."
                ????? ? = 1 >>>?????<<< ? <= 3 {
                    ...`
  - Expected: `بينما`
  - Confidence: 88.0%
  - Type: E1
  - Repairability: Semi Automatic

  **Run 10** (line 1657, offset 63641, length 4):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 20 20 20 20 20 20 20 20 20 20 3f 3f 3f 3f 3f 20 3f 20 3c 3d 20 33 20 7b 0d 0a 20 20 20 20 20 20 20 20 20 20`
  - Context: `...????? ? <= 3 { >>>????<<< (?)
                    ? = ?...`
  - Expected: `دالة`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 11** (line 1663, offset 63798, length 3):
  - Location: `string_literal`
  - Hex context: `20 63 68 65 63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e`
  - Context: `...     assert!(result.is_ok(), " >>>???<<< ?????? ?????? ?? ?????: {:?}",...`
  - Expected: `عام`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 12** (line 1663, offset 63802, length 6):
  - Location: `string_literal`
  - Hex context: `63 6b 28 73 6f 75 72 63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f`
  - Context: `...  assert!(result.is_ok(), "??? >>>??????<<< ?????? ?? ?????: {:?}", result...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 13** (line 1663, offset 63809, length 6):
  - Location: `string_literal`
  - Hex context: `63 65 29 3b 0d 0a 20 20 20 20 20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f`
  - Context: `...t!(result.is_ok(), "??? ?????? >>>??????<<< ?? ?????: {:?}", result.err())...`
  - Expected: `استورد`
  - Confidence: 68.0%
  - Type: E1
  - Repairability: Manual Required

  **Run 14** (line 1663, offset 63819, length 5):
  - Location: `string_literal`
  - Hex context: `20 20 20 20 61 73 73 65 72 74 21 28 72 65 73 75 6c 74 2e 69 73 5f 6f 6b 28 29 2c 20 22 3f 3f 3f 20 3f 3f 3f 3f 3f 3f 20`
  - Context: `...is_ok(), "??? ?????? ?????? ?? >>>?????<<< : {:?}", result.err());
    }...`
  - Expected: `بينما`
  - Confidence: 99.9%
  - Type: E1
  - Repairability: Automatic


## Prevention

1. Add `encoding_guard` to CI that rejects files containing 0x3F in `.sh` files.

2. Never use `replaceAll` without byte-level review.

3. All Arabic text must pass `utf8_validate` before commit.
