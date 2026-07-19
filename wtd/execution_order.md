# MIR Pipeline Execution Order — ترتيب تنفيذ خط أنابيب MIR

## Full Pipeline (create_full_pipeline)

```
[1]  canonicalize        — MIR Canonicalizer (8 transforms)
[2]  mir-validate        — structural + semantic validation
[3]  constant-fold       — constant folding optimization
[4]  dce                 — dead code elimination
[5]  copy-propagation    — copy propagation
[6]  gvn                 — Global Value Numbering
[7]  licm                — Loop Invariant Code Motion
[8]  mir-validate        — post-optimization validation
[9]  mir-to-ir           → LLVM IR codegen
```

## Main.rs Pipeline (what actually runs)

```
[1]  canonicalize        — normalize MIR form
[2]  mir-validate        — validate structural + semantic rules
[3]  constant-fold       — constant folding
[4]  dce                 — dead code elimination
[5]  copy-propagation    — copy propagation
[6]  gvn                 — GVN (new)
[7]  licm                — LICM (new)
[8]  mir-validate        — post-optimization validation
[9]  Cfg                 — build CFG + Dominators + LoopInfo
[10] Liveness            — liveness analysis
[11] AliasAnalysis       — alias analysis
[12] MemorySSA           — Memory SSA form (new)
[13] EscapeAnalysis      — escape/stack-heap analysis (new)
[14] mir-to-ir           → LLVM IR codegen
```

## Analysis Auto-Satisfaction

| Analysis Kind | Trigger | Computes |
|--------------|---------|----------|
| Cfg / Dominators / LoopInfo | pass dependency | `MirCfg::build(func)` |
| Liveness | pass dependency | `LivenessAnalyzer::analyze(func)` |
| AliasAnalysis | pass dependency | `analyze_alias(func)` |
| CallGraph | pass dependency | `Terminator::Call → (caller, callee)` |
| ModuleGraph | pass dependency | function index mapping |
| MemorySSA | pass dependency | `MemorySsa::build(func, cfg)` |
| EscapeAnalysis | pass dependency | `EscapeAnalysis::analyze(func)` |

## Invalidation Rules

When a Transform/Optimization pass modifies IR, dependent analyses are invalidated:

| Optimizer | Invalidates |
|-----------|-------------|
| constant-fold | Cfg, Dominators, LoopInfo, Liveness, AliasAnalysis |
| dce | Cfg, Dominators, LoopInfo, Liveness, AliasAnalysis |
| copy-propagation | Cfg, Liveness, AliasAnalysis |
| gvn | Cfg, Liveness, AliasAnalysis, MemorySSA, EscapeAnalysis |
| licm | Cfg, Dominators, LoopInfo, Liveness, AliasAnalysis, MemorySSA |

## Available Pipelines

| Pipeline | Passes |
|----------|--------|
| `validate` | mir-validate |
| `canonicalize` | canonicalize → mir-validate |
| `optimize` | constant-fold → dce → copy-propagation |
| `full` | canonicalize → validate → optimize → gvn → licm → validate → mir-to-ir |

## Analysis Cache Architecture

- TypeId-based generic cache (`AnalysisSlot { generation, value, dependencies, state }`)
- Per-function cache: `Vec<HashMap<TypeId, AnalysisSlot>>`
- Global cache: `HashMap<TypeId, AnalysisSlot>` (for whole-program analyses)
- States: `Valid → Stale → Invalid`
- Bump `global_generation` on invalidation
