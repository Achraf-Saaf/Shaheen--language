# E4-P1 — Match Semantic Parity Micro-Audit

Status: PLANNING
Prerequisite: E4 adversarial audit (35/40, 5 findings confirmed)

## Goal

Before writing code, answer these questions:

1. What data does the exhaustive checker need?
2. Where does that data exist in the Arena path?
3. What canonical helper can we extract?
4. How do Option/Result enum variants get enumerated?

## Research Findings

### Arena: `visit_match_expression` (semantic_arena.rs:4560)
- Bare walker: visits scrutinee + each arm
- NO exhaustiveness, NO type consistency, NO unreachable detection
- Pattern visitors: only `visit_pattern_identifier` (binding) and `visit_pattern_wildcard` do real work
- All other pattern types (`PatternEnum`, `PatternLiteral`, etc.) fall through to `visit_default`

### Legacy: `analyze_match_expression` (semantic/mod.rs:6214)
Complete 3-pass algorithm:
- **Pass 1**: Analyze patterns, track `covered_variants` HashSet, check arm type consistency via `unify()`
- **Pass 2**: Detect unreachable patterns (duplicate enum, duplicate bool, after catch-all)
- **Pass 3**: Exhaustiveness check (enum variant coverage, bool coverage, wildcard requirement)

### Pattern Representation Difference
| Concept | Arena (`Node`) | Legacy (`Pattern`) |
|---|---|---|
| Enum variant | `PatternEnum { name, variant, args }` | `EnumUnit { variant }` / `EnumTuple { variant, bindings }` |
| Wildcard | `PatternWildcard` | `Wildcard` |
| Binding | `PatternIdentifier { name }` | `Binding(String)` |
| Literal | `PatternLiteral { value: NodeId }` | `IntLiteral(i64)` / `BoolLiteral(bool)` / `StrLiteral(String)` |

### Enum Variant Data in Arena
Variants stored IN `ArenaTypeKind::Enum(SymbolId, Vec<ArenaEnumVariantInfo>)`:
```rust
match &scrutinee_type {
    ArenaTypeKind::Enum(name_sym, variants) => {
        // variants: &Vec<ArenaEnumVariantInfo>
        // Each has: name (SymbolId), fields (Vec), discriminant (i64)
    }
}
```

### Option/Result Registration
- `register_builtin_generic_enums()` (line 2330) registers:
  - خيار<ت> { بعض(ت), لا_شيء }
  - نتيجه<ت، هـ> { نجاح(ت), فشل(هـ) }
- `enum_variant_owner` map: `بعض` → `خيار`, `لا_شيء` → `خيار`, etc.

## Canonical Match Checker Design

### Interface
```rust
struct MatchCheckResult {
    errors: Vec<MatchCheckError>,
}

enum MatchCheckError {
    Exhaustiveness { missing: Vec<String> },
    Unreachable { arm_index: usize },
    ArmTypeMismatch { arm_index: usize, expected: ArenaTypeKind, found: ArenaTypeKind },
}

fn check_match(
    scrutinee_type: &ArenaTypeKind,
    arms: &[(pattern_node, body_node)],  // from arena
    pool: &InternPool,
) -> MatchCheckResult
```

### Algorithm (mirroring legacy but using arena types)

**Pass 1: Pattern analysis + type consistency**
```
for each arm:
    identify pattern kind from Node variant
    if PatternEnum → collect variant name into covered_set
    if PatternWildcard/PatternIdentifier → mark catch_all = true
    check body type against first arm's type
```

**Pass 2: Unreachable detection**
```
for each arm (after catch_all encountered):
    → unreachable
if pattern variant already in covered_set:
    → unreachable
```

**Pass 3: Exhaustiveness**
```
if !catch_all:
    if Enum(name, variants):
        missing = variants - covered_set
        if missing not empty → error
    if Boolean:
        if covered_bools.len() < 2 → error
    else:
        require wildcard → error
```

## Questions to Answer

1. **Where to put the canonical checker?**
   - Option A: New module `src/match_checker.rs`
   - Option B: Inside `semantic_arena.rs` as a method
   - Option C: Shared module used by both legacy and arena

2. **How to get body type during pass 1?**
   - Arena: `self.node_types.get(&body_node)` — but this may not be set yet during semantic pass
   - Alternative: Run exhaustiveness check in a later pass (post-type-inference)

3. **How to identify pattern kind from arena Node?**
   - Match on `arena.get(pattern_node)` — checks `Node::PatternEnum`, `PatternWildcard`, etc.

4. **How to get scrutinee type reliably?**
   - `self.node_types.get(&value)` — may be Unknown if scrutinee is complex
   - Need to ensure type is resolved before check

## Exit Criteria

- All questions answered
- Canonical checker interface defined
- No code changes yet (E4-P2 will implement)
