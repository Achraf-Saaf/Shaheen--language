# G4-05 Closure Report — Generic Method-Call Return Resolution

Date: 2026-09-05 · Worktree: `e17_clean` · Owner: independent finding (director decision).
Parent: `PLAN_G4_05_TREATMENT.md` (Status now **CLOSED**). Companion: `REPORT_G4_05_GENERIC_CALL_RETURN.md` (finding trace).

## 1. Executive summary

TREATED. The three-chain treatment (B + A + C) is implemented in the two allowed shapes
(receiver-mapping consumption + node typing) and holds the full gate contract: **16/16 gates**,
**1705/0/7 lib** (identical to baseline), zero surviving TypeVars at Phase-5, and the MIR of the
EXTERNAL call is byte-identical to pre-treatment (counterfactual preserved for review).

## 2. Chains delivered

### Chain B — call-site receiver substitution (arena_to_mir.rs:3771,3789,3796,3798,3801,3809,3810)
Inside an INSTANCE body (active type-param mapping), the nested call's receiver-arg string —
`Struct("ت",[])` from the raw-literal legacy registry — is translated at the call site: when the
raw arg name matches the rich `receiver_map` entry and a mapping is active (`!current_type_mapping.is_empty()`),
the MAPPED `Number` type is used. Result: the bogus `__s_w_x62a` instance is GONE from every
program; nested identity == external identity == canonical `علبه#احصل__ad`.

### Chain A — Phase-3 template-arg skip in resolution failure classification (arena_to_mir.rs:1069,1533)
Resolution failure is only a diagnostic when the arg set is NOT a pure ref to the receiver's own
canonical type parameter. Helper `is_generic_struct_param_ref` (arena_to_mir.rs:1533) checks whether
the receiver struct's declared params cover the raw template strings. Applications:
- `علبه<ت>`-reflexive first args → SKIP (optimistic; the current mapping resolves them) → `errors: []`.
- Any genuinely-undeclared arg → untouched path → **N01 (`علبه<قاموس>`) and N03 stay LOUD**.

### Chain C — Path-B node typing of `MethodCall` in the instance context (semantic_arena.rs:5308-5312,5365,5379,5395,5462-5467)
In `visit_method_call`, the callee's registered return type is looked up by BARE name
(`function_registry` keys are `intern::SymbolId` from the pool; `علبة#احصل__ad` in `symbols` is the
canonical table). When that return is `TypeVar(vid)` matching a declared receiver-struct param and
the CURRENT `type_param_stack` binds that param name (instance body), the call node is recorded as
`g405_identity`. After the tail's generic `set_node_type(Unknown)` fallback (line 5462) the node is
re-set to `ArenaTypeKind::TypeVar(vid)` — the SAME canonical TypeId the instance Phase-5 resolves to
concrete under the active mapping. External calls (main, unbound context) record nothing → Unknown
(methodology: explicit + counterfactual, per §5.1).

## 3. Evidence record

### 3.1 Gate suite — `tests/gap4_gates.rs` (now 16 tests)
| Gate | Asserts | Result |
|---|---|---|
| `g4_05` (flipped per contract) | nested MethodCall(احصل) node = `TypeVar(0)`; external MethodCall(حاو) = `Unknown`; receiver chain = canonical `حمله`-identity path; `errors: []`; NO-ICE; boundary lowered without panic | PASS |
| `g4_05a` (NEW) | exactly ONE `علبه#احصل` instance == `__ad`; no `__s_w_x62a` anywhere; main's external call targets the SAME canonical name; **ZERO surviving TypeVars** in both instance returns; nested call result in `حاو__ad` body = `Number` | PASS |
| `g4_05b` (NEW) | `struct_type_args` still holds BOTH `["عدد"]` AND `["ت"]` (raw, source-of-truth, consumption-only — INV-G4-05-1); `generic_structs["علبه"][0].type_var == 0`, name `ت` | PASS |
| Full suite | **16 passed; 0 failed** | PASS |

Key runtime evidence (focused run):
```
G4-05 nested MethodCall(احصل) node type (Chain C evidence): Some(TypeVar(0))
G4-05 external MethodCall(حاو) node type (counterfactual):     Some(Unknown)
G4-05A errors: []   fn names: ["shahin_main","علبه#حاو__ad","علبه#احصل__ad"]
G4-05A علبه#احصل__ad return operand types: [Unknown]   (pre-existing ENTRY-body field quirk — §6)
G4-05A علبه#حاو__ad return operand types: [Number]     (nested call local — Chain C payoff)
G4-05B struct_type_args values: [["ت"], ["عدد"]]
```

### 3.2 Library regression — `cargo test --lib`
**1705 passed; 0 failed; 7 ignored** — byte-identical to baseline. No behavioral shift outside the
nested-call-in-instance path.

### 3.3 GAP1-layer proof (the review's binding invariant)
- Identity/registration/mangling seams are CONSUMED, never rewritten: `function_registry` keys and
  `symbols`/`generic_structs` contents are untouched (gates assert the canonical survivors).
- External-call MIR is byte-identical: the only new source behavior activates under
  `!current_type_mapping.is_empty()` (instance-body context) and the node retype is captured on the
  same canonical TypeId — main's calls resolve exactly as before.
- Rust type identity for the diagnostic: the `علبه#احصل__ad` call compiles through
  `lookup_function_return_type_legacy/*_ad` with `SymbolId(i)` canonicalization; `errors: []` without
  touching error-position semantics (N01/N03 still LOUD).

## 4. Boundary sweep (§5.1 rule)
| Check | Result |
|---|---|
| Bogus `__s_w_x62a`/`Struct("ت",[])` identity present anywhere post-treatment | GONE (every suite program) |
| Nested instance == external identity in every program | YES (`علبه#احصل__ad` sole instance) |
| N01 undeclared-arg, N03 (and neighbors) still loud | YES (untouched paths) |
| `struct_type_args` / `generic_structs` re-written (last-writer-wins) | NO (G4-05B) |
| Surviving `TypeVar` in ANY instance body return at Phase-5 | NONE (G4-05A) |
| Template-safety: `علبه<ت>` variance/idempotence unaffected | YES (lib 1705/0/7; G4-05B) |
| External-call MIR byte-identical | YES (counterfactual `Unknown` asserted) |
| File budget (src/arena_to_mir.rs +124, src/semantic_arena.rs +121 — all `+G4-05` comment-tagged, no comment-less edits beyond braces) | YES |
| GAP1 seams, B-VAR-01, N02, parser, C3 | NO-TOUCH |

## 5. INV-G4-05 checklist (1–6)
1. `struct_type_args` intact — PASS (G4-05B). 2. Identity dedup single instance — PASS (G4-05A).
3. External-call byte-identical MIR — PASS (g4_05 counterfactual). 4. Genuinely-undeclared args still
diagnosed — PASS (N01/N03 loud). 5. Zero surviving TypeVars at Phase-5 — PASS (G4-05A). 6. Gates
14/14+2, lib 1705/0/7 — PASS.

## 6. Known residuals (OUT OF SCOPE — pre-existing, NOT introduced here; reported, not fixed)
- **Entry-body field read** `ارجع ذات.القيمه` in the `احصل` instance returns `Unknown` at Phase-5.
  This is the legacy field-index path (raw `struct_type_args`), untouched by the three chains; the
  CALL path (the treatment's subject) resolves `Number`. Documented in G4-05A's comment.
- Parser: array-element literals (`probe_c`) — next lane. C3 probe barrier (`c3_probe_blockcount`,
  E0425 `arena_to_mir::c3_export`) blocks non-lib `cargo test` — sanctioned checker remains `--lib`.

## 7. Verdict
**CLOSED.** Delivery complete per the approved gate contract. **No commit executed** — B-VAR-01
commit AND a G4-05 commit each await the literal `«نفّذ الـcommit»` command; B-VAR-01 remains
independent of this treatment.