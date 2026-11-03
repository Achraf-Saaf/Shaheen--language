use crate::pass_manager::{AnalysisManager, PassContext, PassResult};
use std::any::TypeId;

/// Analysis identifiers used for dependency and invalidation tracking
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnalysisKind {
    Cfg,
    Dominators,
    LoopInfo,
    Liveness,
    AliasAnalysis,
    CallGraph,
    ModuleGraph,
    MemorySSA,
    EscapeAnalysis,
}

impl AnalysisKind {
    pub fn type_id(&self) -> TypeId {
        TypeId::of::<AnalysisKind>()
    }
}

/// The kind of a pass — used for scheduling, reporting, and grouping
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PassKind {
    Analysis,
    Validation,
    Transform,
    Optimization,
    Verification,
    CodeGen,
}

impl PassKind {
    pub fn name(&self) -> &str {
        match self {
            PassKind::Analysis => "analysis",
            PassKind::Validation => "validation",
            PassKind::Transform => "transform",
            PassKind::Optimization => "optimization",
            PassKind::Verification => "verification",
            PassKind::CodeGen => "codegen",
        }
    }
}

/// Core Pass trait — every pass in the pipeline implements this
pub trait Pass {
    fn name(&self) -> &str;
    fn kind(&self) -> PassKind;

    /// Execute the pass
    fn run_pass(&self, ctx: &mut PassContext, analyses: &mut AnalysisManager) -> PassResult;

    /// TypeIds of analyses required before running this pass
    fn dependencies(&self) -> Vec<TypeId> {
        Vec::new()
    }

    /// TypeIds of analyses invalidated by this pass (if it changed the IR)
    fn invalidates(&self) -> Vec<TypeId> {
        Vec::new()
    }

    /// Preconditions required by the pass contract (from spec/passes/)
    fn requires(&self) -> Vec<&str> {
        Vec::new()
    }

    /// Invariants preserved by this pass (from spec/passes/)
    fn preserves(&self) -> Vec<&str> {
        Vec::new()
    }

    /// Path to the specification contract file under spec/passes/
    fn contract_path(&self) -> Option<&str> {
        None
    }
}

/// Wrapper for closure-based passes
pub struct FnPass {
    name: String,
    kind: PassKind,
    run: Box<dyn Fn(&mut PassContext, &mut AnalysisManager) -> PassResult>,
    deps: Vec<TypeId>,
    inv: Vec<TypeId>,
    reqs: Vec<String>,
    pres: Vec<String>,
    contract: Option<String>,
}

impl FnPass {
    pub fn new<F>(name: &str, kind: PassKind, f: F) -> Self
    where
        F: Fn(&mut PassContext, &mut AnalysisManager) -> PassResult + 'static,
    {
        Self {
            name: name.to_string(),
            kind,
            run: Box::new(f),
            deps: Vec::new(),
            inv: Vec::new(),
            reqs: Vec::new(),
            pres: Vec::new(),
            contract: None,
        }
    }

    pub fn with_dependencies(mut self, deps: Vec<TypeId>) -> Self {
        self.deps = deps;
        self
    }

    pub fn with_invalidates(mut self, inv: Vec<TypeId>) -> Self {
        self.inv = inv;
        self
    }

    pub fn with_deps(mut self, deps: Vec<AnalysisKind>) -> Self {
        self.deps = deps.iter().map(|d| d.type_id()).collect();
        self
    }

    pub fn with_invalidate(mut self, inv: Vec<AnalysisKind>) -> Self {
        self.inv = inv.iter().map(|d| d.type_id()).collect();
        self
    }

    pub fn with_requires(mut self, reqs: Vec<&str>) -> Self {
        self.reqs = reqs.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn with_preserves(mut self, pres: Vec<&str>) -> Self {
        self.pres = pres.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn with_contract(mut self, path: &str) -> Self {
        self.contract = Some(path.to_string());
        self
    }
}

impl Pass for FnPass {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> PassKind {
        self.kind
    }
    fn run_pass(&self, ctx: &mut PassContext, analyses: &mut AnalysisManager) -> PassResult {
        (self.run)(ctx, analyses)
    }
    fn dependencies(&self) -> Vec<TypeId> {
        self.deps.clone()
    }
    fn invalidates(&self) -> Vec<TypeId> {
        self.inv.clone()
    }
    fn requires(&self) -> Vec<&str> {
        self.reqs.iter().map(|s| s.as_str()).collect()
    }
    fn preserves(&self) -> Vec<&str> {
        self.pres.iter().map(|s| s.as_str()).collect()
    }
    fn contract_path(&self) -> Option<&str> {
        self.contract.as_deref()
    }
}
