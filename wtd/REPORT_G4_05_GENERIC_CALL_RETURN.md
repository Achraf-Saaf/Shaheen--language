# G4-05 Finding — Generic Call-Return Resolution (independent, NOT opened)

**Status:** Investigation only. No code changed. Lane NOT opened.
**Owner decision:** PENDING (touches the GAP1 call-site/registration boundary — see §6).
**Gate pinned today:** `tests/gap4_gates.rs::g4_05_nested_method_call_canonical` — PASS with
`MethodCall(احصل)` node type = `Unknown` (printed evidence, currently asserted).

---

## 1. What G4-05 is

A method call **inside a monomorphized generic-method body**, on a receiver that is an inner
generic instance of the SAME generic struct:

```shahin
هيكل علبه<ت> {
    القيمه: ت
    داله احصل(ذات) -> ت { ارجع ذات.القيمه }
    داله حاو(ذات، س: ت) -> ت {
        متغير داخلي = علبه<ت> { القيمه: س }
        ارجع داخلي.احصل()
    }
}
داله main() -> عدد {
    متغير ا = علبه<عدد> { القيمه: 5 }
    متغير ن = ا.حاو(9)
    ارجع ن
}
```

Expected: `داخلي.احصل()` returns `Number` (the receiver is `علبه<ت>` under mapping `{0→Number}`,
so `احصل`'s `-> ت` is `Number`). Observed: the semantic `MethodCall(احصل)` node type is `Unknown`,
and Phase-5 produces a **bogus instance** for the nested callee plus a false conflict error.

## 2. Observed evidence (2026-09-05, post-B-VAR-01)

```
G4-05 nested MethodCall(احصل) node type (slot-B evidence): Unknown
G4-05 struct literal instances:  علبه<ت> -> [TypeVar(0)]          (G4-B canonical inner ✓)
instantiation structure:          TypeId(14) -> ["ت"]             (inner literal, RAW string)
                                  TypeId(15) -> ["عدد"]           (outer literal)
errors: ["Could not resolve concrete types for generic call: علبه#احصل"]
MIR fns: [..., "علبه#حاو__ad", "علبه#احصل__s_w_x62a"]            (bogus nested instance PRESENT)
```

All assertions in the gate pass today only because the failure surfaces are **printed, not
asserted**. The bogus-identity goal stated in the gate comment ("`علبه#احصل__s_w_x62a`
(Struct("ت",[])) must be GONE") is **NOT achieved**.

## 3. Root cause — one asymmetry, three leak sites

G4-B made the **node-level** kind of the inner literal correct (`Struct(علبه,[TypeVar(0)])`,
fields substituted → `القيمه: TypeVar(0)`). But the **string-level registry**
`struct_type_args: TypeId → Vec<String>` (semantic_arena.rs:5633) still stores the **raw
template argument string `"ت"`** for that instance — it is populated from the parser's
`concrete_type_names` and never substituted. Four consumers read those raw strings:

| # | Site | Effect |
|---|------|--------|
| A | `semantic_arena.rs:5331-5352` — `visit_method_call` Path B | zips declared params with `["ت"]` → request `("ت","ت")`; Phase-3 cannot resolve `"ت"` → **false error** at `arena_to_mir.rs:1183` |
| B | `arena_to_mir.rs:3729-3753` — call-site `receiver_map` | maps `ت → receiver_typevar_for_arg("ت")` → `Struct("ت",[])` (`arena_to_mir.rs:1510-1518`) → **real bogus instance** `علبه#احصل__s_w_x62a` registered via the A1 seam |
| C | `semantic_arena.rs:5299-5361` — call node typing | Path B never calls `set_node_type(id, …)` → node stays `Unknown`; the lowering fallback `method_return_types["علبه#احصل"]` (arena_to_mir.rs:3769-3781) was interned at Phase-2 with an **empty mapping** (`-> ت` → `TypeVar(0)`, arena_to_mir.rs:971-975) and is never substituted per instance |
| D | `arena_to_mir.rs:1096`, `1556` — string reconstruction for unification | same raw-string reads; the Phase-3 request error already captured by A |

**Single root model:** per-instance type materialization for **calls** is driven by
`struct_type_args` raw strings, and no site substitutes the receiver's argument through the
ACTIVE `current_type_mapping` (which exists only during Phase-5 lowering). G4-B closed the
literal-node path; the call/registration paths still consume the template string.

## 4. Boundary / ownership (director decision needed)

The plan's §6 rule 1 classifies "how the call-site builds `typevar_map` / how the instance is
enqueued" as **GAP1** ownership. Chain B is exactly that surface. Therefore opening G4-05
requires an explicit decision:

- **Option 1 (recommended):** create a **new lane G4-05 treatment** with explicit approval,
  scoped to (a) call-site arg substitution under the active mapping and (b) semantic call-node
  typing — with a hard NO-TOUCH on the GAP1 registration/mangling seams (verify the OUTER calls
  `ا.حاو(9)`, `ا.مرر(9)` produce byte-identical MIR).
- **Option 2:** reopen the GAP1 lane for the call-site `receiver_map` derivation only, and keep
  the call-node typing (Chain C) in G4-05. Splits one root cause across two lanes — not advised.
- **Option 3 (defer):** leave G4-05 as finding; the false error (Chain A) is audible but
  functional-harmless (the semantic request is never enqueued); Chain B's bogus instance only
  materializes for nested generic receivers — currently unreachable in released features.

## 5. Proposed fix directions (design only — NOT implemented)

1. **Chain B:** at the call site (arena_to_mir.rs:3730-3743), derive `receiver_map` from the
   RECEIVER NODE's kind args (TypeIds — already `TypeVar(0)` post-G4-B) via `mir_type_id_of`
   under `current_type_mapping`, instead of `struct_type_args` strings. Under `حاو`'s mapping
   this yields `{0→Number}` — the same seam + mangle as Phase-5, no registration change.
2. **Chain A:** suppress/replace the Phase-3 error when a request arg string is an unresolved
   param name inside an instance body (the MIR side re-derives it) — never silence real errors
   (years G4-N01/N03 loud surfaces must stay loud).
3. **Chain C:** type `MethodCall` nodes from substituted return annotations — at Phase-5, resolve
   the callee's `-> ت` through the active mapping, so the call local is `Number`, not Void/wrong.

## 6. Required gates (if the lane is approved)

- Flip `g4_05` assertion: `MethodCall(احصل)` node type `Unknown` → resolved concrete; assert the
  call local is `Number`.
- Assert ZERO bogus nested identities (`علبه#احصل__s_w_x62a` and any `Struct("ت",[])` mapping).
- Assert `errors: []` for the G4-05 program (Chain A silenced only for template args).
- Regression: `cargo test --lib` 1705/0/7 unchanged; outer-call MIR byte-identical.
- N02/probe_c/parser array grammar untouched.

## 7. Remaining-lane ordering (dependency-ordered proposal)

1. **Decision: G4-05 ownership** (above) — unblocks.
2. **G4-05 treatment** — ONE front, per approval scope.
3. **Parser grammar lane** — array-element literals (`مصفوفة [1, 2, 3]`, `probe_c`) blocks a
   wide `.wtd` test surface (C-CFGs, comprehensive/generics suites).
4. **C3 blocker lane** — untracked `tests/c3_probe_blockcount.rs` (E0425, `c3_export`) is the only
   thing keeping full `cargo test` (non-lib) from running; close it, then run the FULL suite.
5. **Re-run full `cargo test`** as the global regression anchor before any further lanes.