# MIR Invariants

## Structural Invariants

1. **Entry Block**: Block 0 is always the entry point
2. **Terminator Presence**: Every block ends with exactly one terminator
3. **Reachable Blocks**: All blocks reachable from entry must be valid
4. **Local Reference**: All local IDs referenced must be declared in function locals
5. **Param Count**: param_count ≤ locals.len()

## Semantic Invariants

1. **Storage Matching**: Every StorageLive has matching StorageDead
2. **Move Validity**: Moved values are not used afterward
3. **Borrow Rules**: No mutable and immutable borrows overlap
4. **Place Validity**: All places are properly initialized before use
5. **Control Flow Integrity**: All goto targets exist

## CFG Invariants

1. **DAG Property**: CFG forms a directed acyclic graph (ignoring backedges)
2. **Dominance**: Entry dominates all reachable blocks
3. **Loop Structure**: Loops have single entry point (header)
4. **No Unreachable Instructions**: Instructions followed by Return/Goto are reachable