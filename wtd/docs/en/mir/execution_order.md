# Execution Order for Compiler Phases

## Phase 1: Parsing
1. Lexer → Token stream
2. Parser → AST
3. AST Normalizer → Normalized AST

## Phase 2: Semantic Analysis
1. Type checking
2. Scope resolution
3. Closure capture analysis

## Phase 3: MIR Generation
1. Arena AST → MIR lowering
2. MIR canonicalization
3. MIR validation

## Phase 4: MIR Analysis
1. CFG construction + Dominators
2. Loop detection
3. Liveness analysis
4. Alias analysis
5. Call graph construction
6. Memory SSA construction

## Phase 5: MIR Optimization
1. Constant folding
2. GVN (Global Value Numbering)
3. Dead code elimination
4. Copy propagation
5. CSE
6. LICM (Loop Invariant Code Motion)

## Phase 6: LLVM IR Generation
1. MIR → IR lowering
2. IR optimization (LLVM)

## Phase 7: Code Generation
1. LLVM IR → Object code
2. Linking

## Passes Dependencies
```
mir-validate ← mir-canonicalize
constant-fold ← (no deps, invalidates: none)
dce ← cfg, invalidates: cfg, dominators, loop-info
copy-propagation ← (no deps), invalidates: cfg
gvn ← cfg, invalidates: none
licm ← cfg, dominators, loop-info, invalidates: cfg
memory-ssa ← cfg, dominators, invalidates: none
ssa-analysis ← cfg, invalidates: none
```