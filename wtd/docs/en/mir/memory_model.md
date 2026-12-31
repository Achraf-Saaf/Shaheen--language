# MIR Specification

## Memory Model

MIR uses a **borrow checker** model inspired by Rust:
- Each value has a single owner
- Borrows (references) are tracked with lifetimes
- Move semantics prevent use-after-move errors

## Ownership

- **Move**: Transfers ownership, source becomes uninitialized
- **Copy**: Duplicates value (requires Copy trait)
- **Borrow**: Immutable reference (&T)
- **MutBorrow**: Mutable reference (&mut T)

## Control Flow Graph

```
BasicBlock {
    id: BlockId,
    instructions: Vec<Instruction>,
    terminator: Terminator,
}
```

- Each block has unique ID
- Terminator defines outgoing edges
- CFG enables loop detection and dominance analysis

## SSA Properties

MIR maintains SSA-like properties:
- Each local assigned once (before optimization)
- Phi nodes represented through block parameters
- Def-Use chains enable dead code elimination