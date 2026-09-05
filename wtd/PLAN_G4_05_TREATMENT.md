# G4-05 Treatment Plan + Gate Contract — Draft for Architectural Review

Status: **CLOSED — treatment delivered (Chains B+A+C), evidence in REPORT_G4_05_CLOSURE.md. Gates 16/16, lib 1705/0/7. No commit made (awaiting director).**
Review gate: architectural review (director) BEFORE any code, same discipline as G4-A/B/B-VAR-01.
Ownership: **independent finding** (director decision 2026-09-05). **GAP1 stays CLOSED.** The old
GAP1 registration/mangling seams are consumed, never modified as a "quick fix".

---

## 0. Design decision (locked)

**Per-instance substitution at CONSUMPTION time, under the ACTIVE receiver mapping, reusing the
Phase-5 canonical operation — no new abstraction, no registry mutation.**

- The active receiver mapping IS `current_type_mapping` (`arena_to_mir.rs:192`), installed by
  Phase-5 while lowering the enclosing instance (e.g. `علبه#حاو__ad` with `{0→Number}`).
- `struct_type_args` (`semantic_arena.rs:5633`, `TypeId → Vec<String>`) remains the **source of
  truth** for argument names. It is NEVER rewritten; its STRING args are substituted only at the
  consumption sites, under the active mapping. (Same principle as B-VAR-01: consumption-time
  substitution, no mutation of canonical registries.)
- The substitution of a template arg string must go through the declared param's canonical id:
  arg `"ت"` (a param NAME) → declared `(ت, id=0)` → `current_type_mapping.get(0)` → `Number`.
  Concrete args (`"عدد"`, `"قائمه<عدد>"`) keep the existing `receiver_typevar_for_arg` path
  (`arena_to_mir.rs:1510`), which is itself UNCHANGED.

### Why not reopen GAP1

GAP1 fixed registration / receiver instantiation / method identity for the OUTER call chain
(`علبه<عدد>` → template → instance). What G4-05 exposes is a **per-instance substitution gap in
the generic-call RETURN path for NESTED receivers** — touching the GAP1 seam as a *consumer*, not
as a defect in it. Reopening GAP1 would re-license a closed lane for a defect that lives in the
consumption sites. `struct_type_args`'s raw-string semantics is correct; the bug is that no site
substitutes it under the active mapping.

---

## 1. Scope (exactly three chains from the finding)

Evidence / full trace: `REPORT_G4_05_GENERIC_CALL_RETURN.md`.

| Chain | Defect | Site (evidence) |
|---|---|---|
| **B** | call-site `receiver_map` derived from RAW arg strings (`"ت"` → `Struct("ت",[])` ), registering a BOGUS instance `علبه#احصل__s_w_x62a` | `arena_to_mir.rs:3729-3753` |
| **A** | semantic Path-B request `("ت","ت")` cannot be resolved at Phase-3 → FALSE error `Could not resolve concrete types for generic call` | `semantic_arena.rs:5331-5352` → `arena_to_mir.rs:1183` |
| **C** | `MethodCall(احصل)` node never typed in Path B → `Unknown`; call-local type never substituted | `semantic_arena.rs:5299-5361`, `arena_to_mir.rs:3769-3781` |

Out of scope (blocked here): parser array-element grammar, C3 (`c3_probe_blockcount`), N02.

---

## 2. Mechanism per chain

### 2.1 Chain B — call-site receiver_map under the active mapping (identity correctness)

At the MethodCall lowering arm (`arena_to_mir.rs:3729-3748`), for a GENERIC-struct receiver
under an **active** `current_type_mapping` (i.e. lowering an instance body), derive the map as:
for each `(declared_param, arg_string)` pair, if `arg_string` is a declared param NAME of the
struct (`lookup_generic_struct_legacy(union)`), resolve its CanonicalTypeVar id and substitute it
through `current_type_mapping` → leaf/composite ShahinType; OTHERWISE (concrete arg) keep the
existing `receiver_typevar_for_arg` path verbatim.

- Result under `علبه#حاو__ad` (`{0→Number}`): `receiver_map = {0→Number}` (identical to the
  external-call mapping), so `register_generic_call_instantiation("علبه#احصل", {0→Number})` +
  `mangle_name_from_map` produce the SAME instance identity an external `ا.احصل()` would. The
  bogus `Struct("ت",[])` mapping never forms.
- **Template safety:** when `current_type_mapping` is empty (plain/template lowering, Phase-2
  context), the new branch is inert — behavior is byte-identical to today. No invented mapping.
- **Seam discipline:** `register_generic_call_instantiation`, `mangle_name_from_map`, and
  `receiver_typevar_for_arg` are CALLED, never edited.

### 2.2 Chain A — false-error suppression (diagnostic hygiene)

The semantic Path-B request is inherently template-level when its arg strings are the enclosing
instance's param names. The MIR call-site (2.1) is the authoritative re-derivation. Therefore, in
the Phase-3 request consumer (`arena_to_mir.rs:1037-1184`), when `resolve_type_name_to_shahin`
fails for an arg string that IS a declared param name of the request's struct, treat the request
as template-level: **skip silently (no enqueue, no error)**. All other failures keep today's loud
behavior.

- N01/N03 stay loud: their args are genuinely bad names (`قاموس` undeclared, malformed), NOT
  declared param names of the owning struct → the skip does not swallow them. Gate asserts both.
- The skip must also NOT swallow the E20018 incomplete-param surface (`arena_to_mir.rs:1150-1156`).

### 2.3 Chain C — MethodCall node identity + typed return (node correctness)

In `visit_method_call` Path B (`semantic_arena.rs:5329-5361`), AFTER pushing the request, also
**resolve the callee's return annotation and `set_node_type(id, …)`** — the same name/stack
resolution G4-A/G4-B established (`type_param_stack` → canonical id). For `احصل(ذات) -> ت`, the
return annotation `ت` resolves to `TypeVar(0)` (canonical), so the node type = `TypeVar(0)`. This
gives the MethodCall the correct IDENTITY, not a fix of the return value only.

- At Phase-5 the call-local type flows through the EXISTING `mir_type_id_of(TypeVar(0))` under the
  active mapping → `Number` (mirrors G4-01 body locals).
- **Phase-2 template safety:** outside an instance context (no active param binding), the return
  annotation resolves to the canonical TypeVar — legal at template level; concrete at Phase-5.
- The callee lookup (`symbols.lookup(method_key)`, Path B) stays untouched.

### 2.4 Identity invariants (must hold post-treatment)

- **INV-G4-05-1** — `struct_type_args` is never written after Phase-2 registration; still holds
  `["عدد"]` and `["ت"]` for the two instances (asserted).
- **INV-G4-05-2** — the nested-call instance identity `علبه#احصل` is keyed ONLY by mappings the
  enclosing mapping produces; it equals the external-call identity for the same mapping
  (mangled names equal; single dedup instance).
- **INV-G4-05-3** — MethodCall node type is never a freshly-minted id (no aliasing; canonical
  TypeVar(0) only) — INV-G4-2/4 analog.
- **INV-G4-05-4** — empty active mapping ⇒ zero behavioral delta (template phase byte-identical).
- **INV-G4-05-5** — no registry created; GAP1 registration/mangling internals byte-identical.
- **INV-G4-05-6** — G4-N01/N03 loud surfaces still fire (no swallow).

---

## 3. File budget

| File | Status | Justification |
|---|---|---|
| `src/arena_to_mir.rs` | **EDIT** (2.1 call-site receiver_map under active mapping; 2.2 Phase-3 template-arg skip) | consumption sites of `struct_type_args` |
| `src/semantic_arena.rs` | **EDIT** (2.3 Path-B `set_node_type` from resolved return annotation) | node typing only |
| `tests/gap4_gates.rs` | **EDIT** (flip `g4_05`; new identity-dedup + N01/N03-still-loud gates; untouched: `b_var_01_*`, `g4_01..04`) | gates per contract |
| GAP1 seams (`register_generic_call_instantiation`, `mangle_name_from_map`, `receiver_typevar_for_arg`), `generic_structs`/`named_types`/`struct_type_args` internals, parser, C3, N02, `typevar_audit` | **FROZEN** | zero touch |

No new production file. No new abstraction.

---

## 4. Gate contract

### 4.1 Positive gates

| Gate | Shape | Expected |
|---|---|---|
| G4-05 (flip) | `داخلي.احصل()` inside `حاو` body | MethodCall(احصل) node type = `TypeVar(0)` (identity); Phase-5 call local `Number`; `errors: []`; ZERO `علبه#احصل__s_w_x62a` / no `Struct("ت",[])` anywhere |
| G4-05A (identity dedup + external-call match) | add `متغير م = ا.احصل()` at main alongside `ا.حاو(9)` | EXACTLY ONE `علبه#احصل` instance; its mangled name == external `ا.احصل()`'s; both call bodies `Number` |
| G4-05B (struct_type_args intact, INV-1) | same program | `TypeId→["عدد"]` and `→["ت"]` both still present; `generic_structs["علبه"]` param id still `0`; no last-writer-wins |

### 4.2 Negative gates

| Gate | Shape | Expected |
|---|---|---|
| G4-N01 (still loud) | `علبه<قاموس>` undeclared arg | unchanged diagnostic + marker; NOT swallowed by the 2.2 skip |
| G4-N03 (still loud) | malformed arg string | unchanged loud behavior |
| G4-05N1 (template safety) | monitor nested call in a NON-instance lowering context | byte-identical to today (no invented mapping, no behavior delta) |

### 4.3 Regression

- `tests/gap4_gates.rs` 14/14 unchanged (flipped G4-05 replaced in-place, +2 new).
- `cargo test --lib` **1705/0/7** identical.
- Outer-call MIR (`ا.حاو(9)`, `ا.مرر(9)`, `ا.اجعل(7)`) byte-identical (INV-4, INV-5).
- Probe parity vs `tests/gap4_probe.rs` (a,b,d,e,f unchanged; `probe_c` parser limitation out).

### 4.4 Wrap rules

- No new ICE / no silent Unknown anywhere in the matrix (N01/N03 markers still loud).
- Any divergence in registration/mangling/intern identity BEYOND per-instance substitution → STOP,
  reopen the GAP1 lane through the director (never silent expand).

---

## 5. Execution order (identity first, then typing) — no parallel fronts

1. **Chain B only** — call-site receiver_map under active mapping. Verify: bogus instance GONE;
   nested instance == external identity; G4-05 flip (identity part) + G4-05A + regression.
   No Chain A/C yet. — **DONE**
2. **Chain A only** — Phase-3 template-arg skip. Verify: `errors: []`; N01/N03 still loud; lib
   regression. — **DONE**
3. **Chain C only** — Path-B node typing. Verify: MethodCall(احصل) = `TypeVar(0)`; call locals
   `Number`; closure gates. — **DONE**
4. **G4-05 Closure report** — evidence record + boundary sweep (§5.1 rule), updated STATUS block.
   — **DONE** (REPORT_G4_05_CLOSURE.md + STATUS above)

No commit at any step without explicit approval. Commit for B-VAR-01 stays **GO, unexecuted**,
pending the literal `«نفّذ الـcommit»` command (it is INDEPENDENT of this plan).

Verify env (mandatory): PATH prepend `A:\wtd\wtd\w64devkit\bin` + `C:\Program Files\LLVM\bin`;
`SHAHIN_LLVM_PREFIX`, `SHAHIN_W64DEVKIT`; `LIB=…dummy_libs;C:\Program Files\LLVM\lib`;
workdir `A:\wtd.worktrees\e17_clean\wtd`. Sanctioned check: `cargo test --lib`.

---

## 6. Dependencies / order with other lanes (director-adopted)

1. **G4-05 Treatment** ← current front (this document).
2. **Parser pass** — `probe_c` array-element literals (`مصفوفة [1, 2, 3]`); unblocks wide `.wtd`
   surface (C-CFGs, generics/comprehensive suites).
3. **C3 probe barrier** — untracked `tests/c3_probe_blockcount.rs` (E0425, `c3_export`); the only
   gate keeping full `cargo test` from running.
4. **Full-suite regression anchor** — `cargo test` once the C3 barrier is closed.