# Parser-Pass Findings — probe_c / Array Elements

Date: 2026-09-05 · Front: lane (2) Parser pass · Independent investigation, NO src edits, NO commit.
Status: **CLOSED — NO DEFECT FOUND (director decision 2026-09-05). PARSER-DIAG-01 DEFERRED (no implementation).**
PARSER-DIAG-01 → **DEFERRED** (Deferred Parser Diagnostics / Language UX backlog): `مصفوفة [1,2,3]`
is invalid grammar (identifier + index-with-commas); the 4-error cascade is diagnostic QUALITY, not
a correctness regression. NOT a fix front. No src edits, no commit.

## 1. Question under investigation

The recorded parser-pass item was: "probe_c parser array-element limitation". Probe C
(`tests/gap4_probe.rs::probe_c_array_element_control`) constructs an array INSIDE a generic
struct-method body via `متغير م = مصفوفة [1, 2, 3]` then reads `م[1]`, and **fails to parse** with:

```
خطأ: كنا نتوقع الرمز RBracket لكننا وجدنا Comma (pos:22)
لا يوجد معرب بادئ للرمز Comma في السطر (pos:23)
لا يوجد معرب بادئ للرمز Comma في السطر (pos:25)
لا يوجد معرب بادئ للرمز RBracket في السطر (pos:27)
```

## 2. Root cause — the recorded "limitation" is a PROBE ARTIFACT

The Arabic grammar defines **two different `[`-constructions**:

| Construction | Meaning | Status |
|---|---|---|
| `[elem, elem, ...]` at expression start | **array literal** (`ArrayLiteral`) | WORKS — `parse_array_literal` → `parse_expression_list` is comma-aware (parser.rs:2435-2467) |
| `مصفوفة<عدد, 100>` / annotation `مصفوفة[عدد, 100]` | **array TYPE** (sized-array type) | handled by `parse_type_name` (parser.rs:2400-2413) |
| `<identifier> [expr]` | **index/subscript** | works for ONE expr; a COMMA list is (correctly) rejected |

`مصفوفة` is an ordinary **identifier** (not a keyword token — lexer only maps `عدد/نص/منطقي`
etc. to `Token::Type`). So `مصفوفة [1, 2, 3]` is parsed as *index* `مصفوفة[1]` → `,` → the
`expect_peek(RBracket)` reject (parser.rs:2462 / 2509-2520) → cascade. There is NO
`مصفوفة [...]` literal constructor in the grammar — the probe used a non-existent form.

## 3. Empirical proof that the array surface works

Same probe, canonical literal syntax, UNCHANGED position (inside the generic body, A4 path):

```
متغير م = [1, 2, 3]
ارجع م[1]
```
Result (gap4_probe.rs, `probe_c_array_element_control` re-run):
```
Probe C — arena state before lowering:
errors: []
fn names: ["shahin_main", "علبه#ثاني__ad"]
test result: ok. 1 passed
```
→ multi-element literal inside a generic struct-method body: **parses, analyzes, lowers
cleanly; canonical single instance identity; NO ICE.** Zero surviving parser gaps on this path.

## 4. Residual observations (no grammar gap)

1. **Diagnostic quality only:** `مصفوفة [1, 2, 3]` yields 4 misleading errors instead of one
   clear "an index takes a single expression; use `[elem, ...]` for a literal". A tiny, safe,
   parser-only improvement is possible (candidate: in `parse_index_expression`, on `Comma`
   after the first index, emit a targeted error and consume to `]`).
2. **Empty literal & mixed elements** are exercised by `tests/c52_arrays.rs` (inference-engine
   integration) and audit PAR-028/SH-004 — all green within the 1705-lib scope.
3. **Full integration-suite green requires the C3 stale-probe removal first:** the E0425 in
   `tests/c3_probe_blockcount.rs` (`arena_to_mir::c3_export()`) blocks compilation of the WHOLE
   integration target — including `c52_arrays`, `sh_soundness_audit`, `gap4_gates`, etc. The
   sanctioned `--lib` cannot see them.

## 5. Recommendation (for director routing)

- **Close the "array-element limitation" as disproven** (evidence above).
- **Optionally** accept the small diagnostic-quality fix (one clear error for index-comma) — it
  is the only concrete, low-risk parser edit this front surfaced. NO new grammar.
- Advance to lane (3) — the **C3 stale-probe barrier** — which is the true gating item for a
  full-suite regression anchor.

No file changes were made to `src/` or the committed surface. `tests/gap4_probe.rs` restored to
its original probe content.