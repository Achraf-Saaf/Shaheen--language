# Phase 3 — Architecture Scaling & Effects

## Step 1 — Canonical Analysis API
- [x] Inspect existing analysis/pass infrastructure
- [ ] Define `AnalysisSlot`, `AnalysisState`, and `Analysis` trait as canonical interface (align naming/semantics)
- [ ] Refactor `AnalysisManager` internals to be slot-centric (HashMap<TypeId, AnalysisSlot>)
- [ ] Add typed accessors: `analysis.get::<T>(func_idx)` / `analysis.set::<T>(func_idx, ...)` / `analysis.get_global::<T>()`
- [ ] Add generation/version + invalidation semantics (stale vs invalid)
- [ ] Update passes to use typed `analysis.get::<T>()` instead of raw kind-based access where applicable

## Step 2 — MIR Specification Docs
- [ ] Create `docs/en/mir/` and `docs/ar/mir/` directories
- [ ] Document `instruction_set.md` (Purpose, Inputs, Outputs, Side Effects, Ownership, Example, Optimization)
- [ ] Document `memory_model.md`, `ownership.md`, `cfg.md`, `ssa.md`

## Step 3 — MIR Invariants
- [ ] Create `docs/en/mir/invariants.md`
- [ ] Update `src/mir_validator.rs` to enforce all stated invariants

## Step 4 — Property System & Value Categories
- [ ] Implement Value Categories (LValue, RValue, XValue, Move, Temporary)
- [ ] Add `MirFunction.properties` core properties (Pure, Const, Inline, Hot, Cold, ...)

## Step 5 — Effect System
- [ ] Create `src/effect/` module (effect.rs, inference.rs, verifier.rs, lattice.rs, ...)
- [ ] Implement hierarchical effect definitions + lattice
- [ ] Implement hybrid inference/verification logic

## Step 6 — Call Graph Integration
- [ ] Create `src/effect/callgraph.rs`
- [ ] Link Call Graph to Effect Inference

## Step 7 — Escape Analysis & Ownership
- [ ] Extend escape analysis using Memory SSA + aliasing
- [ ] Complete ownership tracking and arena integration

## Step 8 — Optimizers
- [ ] Implement Load/Store Elimination
- [ ] Implement Global Value Numbering (GVN)
- [ ] Implement Loop Invariant Code Motion (LICM)

