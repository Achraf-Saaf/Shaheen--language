# AO-P2-S4-JSON-PKG-DEFECT-01 — JSON parser accepts invalid JSON and emits invalid UTF-8 (recorded before fix)

**Slice:** P2 / S4 — JSON runtime + packages.
**Recorded:** 2026-12-23, before any edit to `src/qamar/runtime.c`.
**Frozen basis:** `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` §0/§2.
**Binary measured:** `D:\wtd\wtd\target\debug\shahin.exe`.
**Probes:** `%TEMP%\s4json_exact.py`, `%TEMP%\s4json_ctl.py`,
`%TEMP%\s4json_badutf8.py`, `%TEMP%\s4json1.py`, `%TEMP%\s4base.py`.

## Measured baseline (identical on Legacy default and Arena `--arena`)

| Input / call | Measured result | Contract violation |
|---|---|---|
| `جيسون_حلل("01")` | non-NULL; stringifies as `1` | leading zeros are not valid JSON |
| `جيسون_حلل("-01")` | non-NULL; stringifies as `1` | leading zeros after `-` are not valid JSON |
| `جيسون_حلل("1e999")` | non-NULL; stringifies as `inf` | number out of finite range; invalid JSON output |
| `جيسون_حلل("10000000000000000000000")` | non-NULL; stringifies as `9223372036854775807` | i64 overflow silently saturates |
| `جيسون_حلل("\"\\uD800\"")` | non-NULL; stringify bytes `"\xed\xa0\x80"` | lone high surrogate accepted; invalid UTF-8 |
| `جيسون_حلل("\"\\uDC00\"")` | non-NULL; stringify bytes `"\xed\xb0\x80"` | lone low surrogate accepted; invalid UTF-8 |
| `جيسون_حلل("\"a\\u0000b\"")` | non-NULL; `طول_نص` = 1; stringify `"a"` | silent truncation at embedded NUL |
| raw newline/tab in string (`"a\nb"`, `"a\tb"`) | both non-NULL / ACCEPT | unescaped U+0000..U+001F must be rejected |
| invalid UTF-8 bytes in input file (`"a\xffb"`) | non-NULL / ACCEPT, no diagnostic | JSON input must be valid UTF-8 |
| `جيسون_احصل_عدد` on BOOL node `true` | prints `1` | accessor treats BOOL as NUMBER |
| `جيسون_حلل("1e-400")` | non-NULL | underflow/range error accepted in baseline |

Trailing commas (`[1,]`, `{"a":1,}`), `1.`, empty input, and missing closing
quotes already failed closed in the baseline; those cells are preserved as
controls. `-0` parsed as integer 0 in the baseline (declared integer model in
prereg §1.1).

## Fix direction

In `src/qamar/runtime.c`:
- validate the whole input as strict UTF-8 in `shahin_json_parse`;
- reject raw control bytes and invalid escapes in `json_parse_raw_string`;
  reject `\u0000`; reject lone/low surrogates and require a complete pair;
- implement strict RFC number grammar (no leading zeros, no `+`, mandatory
  digits in fraction/exponent), check `strtoll`/`strtod` consume the whole
  token, reject `ERANGE`, integer overflow, and non-finite floats;
- make `json_write_node` fail serialization on non-finite numbers so
  `جيسون_نص` returns `"null"` instead of `inf`/`nan`;
- restrict `shahin_json_get_number` to NUMBER nodes.

Guards: controls 1–6 in `tests/p2_s4_json_pkg_controls.rs`; mutations
`p2s4-json-leading-zero-accepted`, `p2s4-json-raw-control-accepted`,
`p2s4-json-lone-surrogate-accepted`, `p2s4-json-nul-escape-accepted`,
`p2s4-json-number-overflow-saturates`, `p2s4-json-get-number-bool`.
