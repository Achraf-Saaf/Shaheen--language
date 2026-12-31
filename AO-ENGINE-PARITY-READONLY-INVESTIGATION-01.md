# AO-ENGINE-PARITY-READONLY-INVESTIGATION-01

**Role:** Team 2 — Evidence Executor
**Authority:** Read-Only Investigation
**Scope:** Old/New semantic engine parity and Arena eturn handling.


## Objective

Investigate the reported discrepancies without modifying source code, tests, configuration, or Git state.


## A. Missing semantic facts

### FunctionSignature extraction


#### FunctionSignature extraction (detailed)
- Old engine (legacy): SemanticAnalyzer in src/semantic/mod.rs uses builtin info via src/semantic/builtins.rs (re-export of uiltin_registry).
- Old engine (Arena semantic): SemanticArena::register_builtins() at src/semantic_arena.rs:802-816 registers all uiltin_registry::all_builtins() into unction_registry with param types Unknown and mapped return types; stored in uiltin_symbols. Also pre-registers user functions (RC3). Facts extracted via sema.iter_function_registry() in src/shadow_mode.rs:130-165 -> CanonicalFact::FunctionSignature (includes builtins if present).
- New engine (constraint gen): collects user functions in unction_sigs on isit_function_declaration (src/type_inference/constraint_gen.rs:1085-1135) only. Builtins not visited as user declarations. No builtin registration into constraint_gen's unction_sigs. extract_new_facts() in src/type_inference/pipeline_bridge.rs:643-660 only emits from esolved.function_sigs -> **missing FunctionSignature facts for builtins**. Also new engine does **not** extract TraitImpl or GenericParams at all.


### Listed missing facts - classification

- Builtins/functions: ??????_???, ???, ???_??_????, ???_????, ????_?????, ??_???_???, ???_???_??, ???? — all present in src/builtin_registry.rs SSOT (owned by both engines). In old-fact extraction they appear via Arena semantic's builtin registration into function registry; in new-engine fact extraction they do **not** appear as FunctionSignature facts because constraint_gen never collects builtins and extract_new_facts only reads unction_sigs. **Classification:** Lost/omitted in new engine's canonical fact extraction (unsupported by extraction layer), not missing from engine capability.**n- Traits/markers: ?????, ????_?????, ????_???????, ???, ???_?????, ??? — present as trait metadata in src/builtin_registry.rs:38-85. Old extracts TraitImpl via 	rait_registry.iter_impls() in src/shadow_mode.rs:196-205. New engine's extract_new_facts does **not** emit TraitImpl at all (enum variant exists in CanonicalFact but no extraction code). **Classification:** Lost/omitted in new engine's canonical fact extraction layer.


## B. Inference variable discrepancy

Reported: old: &mut Str, 
ew: &mut Var(InferenceVar(1))`n
- Inference var representation: TypeVarKind::InferenceVar(usize) defined in src/type_inference/error.rs:25,35. TypeTerm::Var(TypeVarKind::InferenceVar(id)) is the form. normalize_type_str() in src/type_inference/pipeline_bridge.rs:526+ formats as Var(InferenceVar({:?})) style. resolve_with_solution() chases substitutions.
- Creation: ConstraintGen/ConstraintGenerator create fresh vars via fresh(); visit_identifier creates fresh var if not found in scope (src/type_inference/constraint_gen.rs:392-410). visit_let_statement/visit_const_statement create fresh var, emit equality with value type, store in variable_names/variable_types pre-resolution.
- Constraints: emit_eq creates equality constraints; solver applies substitutions.
- Resolution: resolve_gen_result() calls resolve_with_solution() on all variable_types/node_types (src/type_inference/pipeline_bridge.rs:388-420,443-520). resolve_with_solution() chains: if resolved is Var and substitution contains it, it recurses.
- Comparison timing: facts extracted after resolution (extract_new_facts called on resolved). Old facts come from ShadowMode extract_old_facts using SemanticArena state.
- Old form &mut Str vs new &mut Var(InferenceVar(1)): consistent with unresolved inference var. Possible causes: (1) substitution missing/chained incorrectly for that var id; (2) variable created in different scope/identity; (3) resolution applied to different structure; (4) fact extracted from pre-resolution map in some path. C2.6 notes different var numbering is possible. Final type proven as &mut Str requires checking substitution map contents and chain - not observable statically.
- Classification: Unresolved root cause (requires concrete test case/trace). Do not assume equivalence.

## C. Arena return handling

Reported diagnostic: ????? ??? ?????: return`n
- Parser representation (old AST): src/ast.rs:873-899 defines ReturnStatement { pub return_value: Option<Box<dyn Expression>> }. Visitor/dispatch exists (src/visitor.rs:15,73-74,160). 
- Arena AST: src/ast_arena.rs:84 defines Node::ReturnStatement { value: Option<NodeId>, span: SpanId } (line ~462 shows Debug as "Return"). src/arena_visitor.rs:60,379-395 dispatches Node::ReturnStatement { value, .. } to isit_return_statement and visits value if present.
- Conversion: src/convert.rs:~600+ converts old ReturnStatement to arena Node::ReturnStatement with converted value expression (see earlier grep results around convert). 
- Arena semantic dispatch: src/semantic_arena.rs:7372-7450 implements isit_return_statement (ArenaVisitor impl). It visits value if present, sets node type from value or Void, checks return type compatibility against self.current_function_return. It does NOT emit "????? ??? ?????: return" itself.
- "????? ??? ?????" emission: occurs in src/semantic_arena.rs:7244,7269 when resolving an Identifier that is not found in scope/type params/named types/builtins. Also used in other places (see grep). 
- How it could become "????? ??? ?????: return": if the parser/AST conversion misclassifies eturn as an Identifier node (or produces an Identifier node with name "return"/the Arabic token) instead of creating a ReturnStatement node. Then Arena visitor would see Identifier node and resolve it as undefined -> emit "????? ??? ?????: <name>". Also possible if AST-to-Arena conversion fails to match ReturnStatement variant and falls through to treating eturn as expression/identifier in some code path.
- Check dispatch: Arena visitor matches Node::ReturnStatement explicitly; if node is represented differently, dispatch won't hit isit_return_statement. Old parser creates ReturnStatement struct; convert must downcast to it. If tokenization/parsing differs between paths or if conversion has a bug for this specific input shape, misclassification is possible.
- Specific to test input: possible if eturn appears in a context where conversion/normalization behaves differently, or if the node is constructed differently. Need to confirm exact node type produced.
- Classification: Likely AST->Arena conversion/misclassification (parser->arena) causing eturn to be parsed/converted as an Identifier rather than ReturnStatement node, so semantic arena resolves identifier and emits "????? ??? ?????: return". This is consistent with the diagnostic location (identifier resolution). Not inherently a return-handling logic bug in visit_return_statement, but dispatch/misclassification.

## D. Impact assessment


| Discrepancy | Type checking | Trait resolution | Copy/Move decisions | Drop obligations | Borrow/NLL analysis | Ownership gate results |
|-------------|---------------|-------------------|--------------------|-----------------|-------------------|----------------------|
| Missing FunctionSignature facts for builtins (??????_???, ???, ???_??_????, ???_????, ????_?????, ??_???_???, ???_???_??, ????) | Medium-High - if new engine can't resolve/signature-check calls properly due to missing facts; Arena semantic does register builtins, but canonical fact extraction for comparison/parity gates may miss them. | Low - not directly trait impl facts. | Medium - ownership signatures come from builtin_registry via semantic_arena/ownership paths; fact extraction is separate. | Low-Medium - depends on ownership info. | Low-Medium - borrow analysis uses ownership contracts. | Medium - parity/comparison gates may misreport. |
| Missing TraitImpl facts (?????, ????_?????, ????_???????, ???, ???_?????, ???) | Low-Medium - trait resolution uses trait registries (old uses trait_checker/SymbolTraitImplRegistry, new uses trait_registry). Fact extraction gap affects comparison only if not otherwise represented. | High for parity - comparison will report missing TraitImpl facts; actual resolution may still work via registries. | Low - related to Copy/Clone traits conceptually. | Low - Drop trait related. | Low | High for parity reporting. |
| Missing GenericParams facts | Low - affects generic param fact comparison; type checking logic separate. | Low | Low | Low | Low | Medium for parity. |
| Inference var &mut Var(InferenceVar(1)) vs &mut Str | High if unresolved - wrong types propagate. | Medium - trait bounds may fail. | High - Copy/Move depends on resolved types. | High - drop obligations depend on types. | High - borrow/NLL depend on types/references. | High. |
| Arena return as Identifier -> "????? ??? ?????: return" | High - misparse/misclassify prevents correct typing/checking of return. | Low | Medium - move/ownership of returned values affected. | Medium | High - borrow checking around returns affected. | High. |
## Root cause / unresolved

- FunctionSignature/TraitImpl/GenericParams: Root cause is asymmetric canonical fact extraction between old and new engines. Old path (shadow_mode::extract_old_facts) pulls from SemanticArena registries (including builtins via register_builtins) and trait/generic registries. New path (pipeline_bridge::extract_new_facts) only pulls from ResolvedResult.function_sigs/variable_names+variable_types/struct_fields/enum_variants collected by ConstraintGen - it does not collect builtins, does not collect trait impls, does not collect generic params. The data may exist in the new engine's registries/structures but is not surfaced as canonical facts. Unresolved whether intentional exclusion vs bug - requires classification by differential harness per comparison rules.
- Inference var: Unresolved without specific test case; likely resolution/substitution or fact-timing issue.
- Arena return: Likely AST->Arena conversion misclassification - return becomes Identifier node instead of ReturnStatement, causing identifier resolution to emit "????? ??? ?????: return". Location points to conversion/dispatch, not visit_return_statement logic itself.

## Missing evidence

- Specific test cases that produce the reported discrepancies (to trace exact variable identity, substitution maps, and AST node forms).
- Shadow comparison outputs for the reported cases.
- For the inference variable case: the actual substitution map at resolution time, which variable id, and whether it's chained. Also confirm if compare_facts sees the difference before/after resolution.
- For Arena return case: the actual Arena node type produced by convert for that input (debug dump of AST/Arena nodes).


## Recommended next contract (without implementing)

1. **Canonical fact extraction parity**: Either (a) extend extract_new_facts to emit TraitImpl facts (from authoritative trait registry) and GenericParams facts (from constraint gen/registries), and decide whether to include builtin FunctionSignature facts in canonical facts (or normalize comparison to ignore builtins), or (b) explicitly classify these as ExpectedDifference with documented reasons per DiffClassification rules. The extraction layer must be symmetric or differences must be explicitly classified - current state produces Unsupported/Unclassified diffs by design but the root cause is asymmetric extraction.
2. **Inference variables**: Enforce that esolve_gen_result fully resolves all variable/node types before fact extraction; add logging/assertions or ensure substitution chaining covers all inference vars; treat unresolved inference vars in final facts as bugs unless explicitly classified. Also consider normalizing inference var numbering in comparison.
3. **Arena return handling**: Add invariant checking in convert/arena visitor to detect eturn token misclassified as Identifier; trace AST->Arena conversion for ReturnStatement explicitly; if misclassified, fix conversion mapping (not just semantic). Add test to prevent regression.
4. **Parity policy**: Follow existing C2.6 rule - never auto-assign ExpectedDifference; require documented reason. Track builtin/trait/generic fact coverage as explicit gaps.


**STOP after delivering the report.**

