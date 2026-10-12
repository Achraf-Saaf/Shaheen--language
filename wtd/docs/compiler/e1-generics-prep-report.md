# E1-GENERICS-PREP REPORT

**Team:** 2 🟩 · **Task:** E1-PREP-GENERICS — Generic Syntax & AST Architecture (Preparation Track)
**Status:** COMPLETE · **Scope guard honored:** no type-engine promotion, no monomorphization modification, zero edits to Team 1 territory (`type_inference/*`, `typevar_audit.rs`, authority surfaces).

---

## 1. Generic Syntax Grammar

Current **de-facto** grammar (already implemented in the parser):

```text
FunctionDecl   := 'دالة' IDENT TypeParams? '(' ParamList? ')' ('->' Type)? Block
StructDecl     := 'هيكل' IDENT TypeParams? '{' FieldList '}'
EnumDecl       := 'تعداد' IDENT TypeParams? '{' VariantList '}'
ImplDecl       := 'تطبيق' TypeParams? IDENT '{' AssocItems '}'      // parser.rs:2761
TypeParams     := '<' TypeParam (',' TypeParam)* '>'
TypeParam      := 'ثابت'? IDENT (':' BoundList)?                    // const vs type param
BoundList      := IDENT ('+' IDENT)*                                // comma in bounds = ERROR (I9.3.2.2/F5)
Turbofish      := '::' '<' Type (',' Type)* '>'                     // call-site explicit args
```

Target syntax from the director's brief — **E1-GEN-SURFACE gate CLOSED, all proven by tests**:

```text
دالة جمع<ت>(أ: ت، ب: ت) -> ت { رجع أ }        ✅ parses; type_params=[ت]
دالة هوية<ت>(قيمة: ت) -> ت { رجع قيمة }        ✅ parses (name folds to هويه, see §7)
دالة زوج<ت، ص>(...)                            ✅ BOTH params reach AST + Arena (was misdiagnosed, see §6-A3)
هوية::<عدد>(5)                                 ✅ Token::Type accepted as generic arg (G2 fixed)
هوية::<نص>("...")                              ✅ string-literal call path verified
ك inside <ت، ك>                                🚫 hard parser error now (ك = cast keyword, was silent drop)
```

## 2. AST Changes Required

**None structurally. The old AST is already generic-ready:**

| Item | Location | Shape |
|---|---|---|
| `TypeParameter` | ast.rs:641 | `{ name: Identifier, bounds: Vec<Identifier>, kind: TypeParameterKind }` |
| `TypeParameterKind` | ast.rs:633 | `Type` \| `Const { ty: Option<Identifier> }` |
| fn field | ast.rs:654 | `FunctionStatement.type_params: Vec<TypeParameter>` (+ `where_clause: Option<WhereClause>`, parsed but unused) |
| struct field | ast.rs:1135 | same |
| enum field | ast.rs:1353 | same |

Only *behavioral* changes needed post-E1.2: fix G1 (multi-param drop), extend turbofish to accept type-keyword tokens (G2), and optionally thread `where_clause`.

## 3. Arena Representation Required

**Already exists and is wired end-to-end.** Verified by test `conversion_fn_generics_reach_arena`:

```text
Node::FunctionDeclaration { ..., generics: Vec<NodeId> }        ast_arena.rs:285–294
Node::StructDeclaration  { ..., generics: Vec<NodeId> }          ast_arena.rs:295–301
Node::GenericParam { name: SymbolId,                             ast_arena.rs:397–404
                     bounds: Vec<NodeId>,        // trait bounds as TypeAnnotation nodes
                     const_type: Option<NodeId>, // None=type param / Some=const param
                     where_clause: Option<NodeId>, // RESERVED
                     variance: Variance }         // RESERVED
```

Flow: `normalizer.rs:218` preserves `type_params` → `convert.rs:122/183/211/243` allocs `Node::GenericParam` for fn/struct/enum/impl → `semantic_arena.rs:2734 extract_generic_param` mints `ArenaTypeKind::TypeVar(var_id)` + bound strings.

## 4. Existing Infrastructure Reusable (Reconnaissance)

**The director's suspicion was correct — do NOT build GenericFunctionSystem v2.** Inventory:

| Component | Location | Status |
|---|---|---|
| `GenericFnTemplate` | arena_to_mir.rs:15 | `{params, body, type_params, original_name}` — saved per generic fn |
| `GenericMethodTemplate` | arena_to_mir.rs:25 | method specialization templates |
| `RequiredInstantiation` | arena_to_mir.rs:35 | `{fn_key, typevar_map: HashMap<usize, ShahinType>, cache_key}` |
| Instance cache + dedup | arena_to_mir.rs (I8.4) | tested :6104 |
| Dependency graph + cycle detection | arena_to_mir.rs:59–80 (I8.6) | topo order, edges :1040–1060, tested :6161 |
| Work queue + stats | arena_to_mir.rs:43–57 (I8.7.2 `CompilerStats`) | instances_created/cache_hits/max_queue_depth… |
| Mangling | mangling.rs:11–67 | `shahin_type_encoding`, `mangle_name`, `mangle_name_from_map`, `mangle_const_expr`; mirrored at arena_to_mir.rs:1116/1122 |
| Pattern unification | generic_matching.rs:18/114/642 | `PatternType`, `unify`, strict-subset matching |
| Candidate ranking | candidate_ranking.rs (I9.4.3) | specialization selection |
| Legacy registries | semantic_arena.rs:2127/2131 | `register/lookup_generic_function_legacy`, `generic_structs` (:2119) |
| Const generics | `GenericParam.const_type` + `mangle_const_expr` | plumbing present |
| Trait solving for bounds | trait_solver.rs + i9-3-generic-impl-rfc.md | RFC-level design exists |

**Conclusion:** parser→AST→Arena→template→instantiation→mangling chain is ~90% built. What's missing is *activation* in the production path and two parser bugs — not new architecture.

## 5. Missing Infrastructure — STATUS AFTER E1-GEN-SURFACE

1. ~~**G1 fix**~~ ✅ **DONE** (Team 2, parser.rs `parse_type_params_list`). Root cause was NOT the loop: **ك is a reserved keyword** (`keywords.insert("ك", Token::As)` lexer.rs:376, cast operator). Any non-Identifier token where a param name belongs used to be *silently dropped* (`<ت، ك>` → `[ت]`, zero errors). Now: hard parser error + resync to `'>'`. Loop logic itself was always correct.
2. ~~**G2 fix**~~ ✅ **DONE** (Team 2, parser.rs `parse_turbofish_call`). Added explicit `Token::Type` arm — type-keyword names are a distinct NAME class accepted verbatim in argument position, **no Identifier coercion**; downstream already resolves via `name_to_shahin_type` (arena_to_mir.rs:2499–2508). **Bonus latent bug found & fixed:** after the generic list closed, `cur=Gt` while `parse_call_arguments` expects entry at `'('` → off-by-one token consumption reported as missing `')'` at EOF. Was masked for years because Type args aborted earlier in the loop.
3. **Call-site inference trigger** — unchanged, next integration step (see §10).
4. **Where-clause lowering** — reserved fields everywhere; no consumer yet. Deferred.
5. **GenericSignature home** — keep semantic templates in `SemanticArena`, codegen templates in `arena_to_mir`. No third registry.
6. **NEW (G2 follow-up design):** `CallExpression.generic_args: Vec<String>` (ast.rs:809) and Arena-side `Node::Identifier{name}` per arg (convert.rs:408) are stringly-typed "type-name text". Director wants Identifier/TypeName/GenericArgument properly distinguished long-term → introduce typed `GenericArgument` node later; tests `turbofish_generic_args_reach_arena` + `both_params_reach_arena` pin today's contract so migration stays deliberate.

## 6. Parser Ambiguities (empirical, probe-verified)

| # | Case | Behavior | Verdict |
|---|---|---|---|
| A1 | `إذا س < 10 {}` inside non-generic fn | `type_params=[]`, no errors | ✅ safe — `<` only starts params immediately after fn name (parser.rs:396 peek-Lt gate); expr-context `<` untouched |
| A2 | `س < ص && ص > 2` chained comparisons | parse clean | ✅ safe |
| A3 | `<ت، ك>` (Arabic & ASCII comma) | **ROOT CAUSE: ك is reserved (`Token::As`, cast op)**. Non-Identifier tokens after a comma were silently dropped; loop logic itself correct | ✅ FIXED — hard error now; `<ت، ص>` captures both params to Arena |
| A4 | nested `>` inside default args / shifts | n/a — language has no shift/default-arg generics yet | defer |
| A5 | `foo::<عدد>(5)` turbofish | Type-keyword args rejected + **latent cur/peek misalignment** at `'('` handoff | ✅ FIXED both |
| A6 | bounds with `,` instead of `+` | rejected by design (F5 grammar rule, parser.rs:438–442) | ✅ intentional |
| A7 | `اطبع::<نص>(...)` | اطبع is an integrated keyword with its own statement grammar; intercepts before turbofish path | ⚠️ documented — builtins need dedicated syntax tests, not generic-call tests |

## 7. Arabic Syntax Risks

1. **ة→ه folding — LOCATION PINNED (director's 🔴3):** single choke point **`Lexer::normalize_char` (lexer.rs:537–544), applied to every identifier character at scan time in `read_identifier` (lexer.rs:566)**. Full fold set: `أ|إ|آ → ا` (hamza variants), `ة → ه` (ta-marbuta), `ى → ي` (alef-maqsura). It is a lossy canonicalization-by-design so spelling variants of the same word collide into one symbol. The keyword table additionally stores dual spellings manually (lexer.rs:321/357/380 «Normalized» comments). Two policy wrinkles found: (a) harakat (diacritics) are *preserved inside* identifiers (:564–569) while being skipped between tokens — `مَكتوب ≠ مكتب` at byte level; (b) folding happens before any SymbolId exists, so symbol identity, mangling, ABI names and LSP queries ALL inherit the folded form — which retroactively explains the E0.3 ABI registry duality (`مصفوفة_جديدة` legacy vs `مصفوفه_جديده` folded). **Recommendation (decision for director):** do NOT add more substitution rules; instead promote this into a documented, named identifier-canonicalization spec (single function, shared by lexer + mangling + LSP reference-resolution + diagnostics rendering), and decide explicitly whether user identifiers fold or only keywords fold (the latter would break existing corpus using ه-spellings — migration required).
2. **Arabic comma `،` (U+060C) maps to `Token::Comma`** (lexer.rs:744) — works uniformly, including inside `<...>`.
3. Console mojibake hazard unchanged: Arabic renders as `?` in PowerShell output; probes must `\u{...}`-escape before writing to files (method used here).
4. Multi-char underscored params (`نوع_بيانات`) lex fine as single identifiers.
5. RTL punctuation adjacent to ASCII operators (`<`, `->`) shows no interaction issues at token level.
6. **Reserved single-letter keywords collide with natural param names**: `ك` → Token::As (cast). Any single Arabic letter used as a generic param / identifier must be checked against the keyword table; `<ت، ك>` reads naturally but is illegal today.

## 8. Tests

Delivered: **`tests/e1_generics_prep.rs`** — 18 tests (source→lexer→parser→AST + normalizer→convert→Arena bridge). No semantic analysis, no compilation. Final: **18 passed / 0 failed / 0 ignored**:

| Test | Locks |
|---|---|
| generic_fn_single_param_parses | جمع\<ت\> full shape (name/bounds/kind/return) |
| generic_fn_identity_parses | هوية→هويه folding contract |
| generic_fn_two_params_{arabic,ascii}_comma | both params survive (ك→ص swap; ك reserved) |
| **both_params_reach_arena** | GenericParam[0]=ت AND [1]=ص at Arena (director gate) |
| **keyword_type_param_is_hard_error** | G1 regression lock: reserved keyword in `<...>` = error |
| generic_fn_single_trait_bound | \<ت: قابل_للجمع\> |
| generic_fn_multi_bounds_require_plus | `+` chains, folded bound values |
| generic_const_param_with_type | \<ثابت ن: عدد\> → Kind::Const{ty} |
| comparison_not_misread_as_generics / nested_comparison_chain_not_generics | A1/A2 ambiguity guards |
| turbofish_call_parses_without_errors | G2 fixed: `::<عدد>(5)` |
| **turbofish_builtin_type_string_arg** | `::<نص>("...")` string-literal path (اطبع-keyword caveat A7) |
| **turbofish_generic_args_reach_arena** | GenericArgs[] reach Arena as name-carrying nodes (representation contract pinned) |
| arabic_underscored_type_param | نوع_بيانات |
| generic_struct_parses | هيكل صندوق\<ت\> |
| conversion_fn_generics_reach_arena | old AST→`Node::GenericParam` incl. bound interning (Team 1's bridge input) |
| conversion_struct_generics_reach_arena | struct path through convert.rs:183 |

Probe scaffolding (`tests/e1_prep_probe.rs` + out_e1p_probe*.txt) was diagnostic-only and deleted after use.

## 9. Files Team 1 Must NOT Modify (until E1.3 lands)

- `src/parser.rs` — G1/G2 fixes are Team 2's integration work; concurrent edits risk the exact E0.3 drift pattern.
- `src/ast.rs`, `src/ast_arena.rs` — frozen shapes per §2/§3; any change must go through this report first.
- `src/convert.rs`, `src/normalizer.rs` — the verified bridge; tests above pin behavior.
- `tests/e1_generics_prep.rs` — Team 2 ownership.
- Conversely **Team 2 will not touch**: `src/type_inference/*`, `src/typevar_audit.rs`, `src/semantic_arena.rs` authority internals, `src/arena_to_mir.rs` monomorphization core.

Shared-read-only for both teams: `src/intern.rs`, `src/token.rs`, `src/lexer.rs` (folding policy lives here — changes need cross-team note).

## 10. Exact Integration Point After E1.2 — STATUS

```text
E1-GEN-SURFACE gate: CLOSED ✅ (G1+G2 fixed, 18/18 tests, full 14-target sweep green:
1888 passed / 0 failed / 7 ignored + 3 goldens; deltas vs E0.3 baseline all from Team 1's
concurrent additions: --lib+2, c26+1, c31+5, dx3−9)
  └─ Step 1: G1 fix — DONE (hard error on reserved/non-identifier param names)
  └─ Step 2: G2 fix — DONE (Token::Type accepted verbatim + '(' alignment latent fix)
  └─ Step 3: NEXT — call-site inference decision → enqueue RequiredInstantiation into the
             EXISTING arena_to_mir I8.x queue/graph/cache. Team 1's Type Engine resolves
             T-concrete at call sites; Team 2 owns the surface representation only.
  └─ Step 4: Unicode canonicalization policy decision (§7.1) before any LSP/reference work.
  └─ Step 5: where-clause + variance stay RESERVED until basic generics proven end-to-end.
```

**Bottom line:** the director's warning was justified — the infrastructure inventory (§4) shows a near-complete generic system already in tree. Team 2's prep found the two real gaps (G1 silent param drop, G2 turbofish typing) plus the ة→ه folding contract, all captured as executable acceptance tests ready for the post-E1.2 window.
