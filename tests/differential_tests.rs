use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone)]
pub struct PipelineSnapshot {
    pub tokens: usize,
    pub ast_nodes: usize,
    pub normalized_nodes: usize,
    pub arena_nodes: usize,
    pub mir_functions: usize,
    pub ir_hash: u64,
}

impl PipelineSnapshot {
    pub fn from_source(source: &str) -> Self {
        let lexer = Lexer::new(source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let tokens = 0;

        let normalized = normalize_program(&program);
        let normalized_nodes = normalized.statements.len();

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
        let arena_nodes = count_arena_nodes(&arena, root);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        let (mir, _) = a2m.generate_mir(&arena, &sema, root);
        let mir_functions = mir.len();

        let ir = generate_ir_from_mir(
            &mir,
            "diff_test",
            &mut sema,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        )
        .expect("generate LLVM IR for differential snapshot");

        let mut hasher = DefaultHasher::new();
        ir.hash(&mut hasher);
        let ir_hash = hasher.finish();

        Self {
            tokens,
            ast_nodes: program.statements.len(),
            normalized_nodes,
            arena_nodes,
            mir_functions,
            ir_hash,
        }
    }

    pub fn equivalent_to(&self, other: &Self) -> bool {
        self.ast_nodes == other.ast_nodes
            && self.normalized_nodes == other.normalized_nodes
            && self.arena_nodes == other.arena_nodes
            && self.mir_functions == other.mir_functions
            && self.ir_hash == other.ir_hash
    }
}

fn count_arena_nodes(
    arena: &shahin::intern::Arena<shahin::ast_arena::Node>,
    _root: shahin::intern::NodeId,
) -> usize {
    arena.len()
}

#[test]
fn differential_equivalent_sources_produce_same_pipeline() {
    // Two sources that should produce identical AST structure
    let source_a = "دالة اختبار() { متغير س = 5\nارجع س }";
    let source_b = "دالة اختبار() { متغير س = 5\nأعد س }";

    let snap_a = PipelineSnapshot::from_source(source_a);
    let snap_b = PipelineSnapshot::from_source(source_b);

    assert!(
        snap_a.equivalent_to(&snap_b),
        "Equivalent sources should produce same pipeline: {:?} vs {:?}",
        snap_a,
        snap_b
    );
}

#[test]
fn differential_different_sources_produce_different_pipeline() {
    let source_a = "دالة جمع(س: عدد, ص: عدد) -> عدد { ارجع س + ص }";
    let source_b = "دالة جمع(س: عدد, ص: عدد) -> عدد { ارجع س - ص }";

    let snap_a = PipelineSnapshot::from_source(source_a);
    let snap_b = PipelineSnapshot::from_source(source_b);

    assert!(
        !snap_a.equivalent_to(&snap_b),
        "Different sources should produce different pipelines"
    );
}

#[test]
fn differential_deterministic_across_runs() {
    let source = "دالة اختبار() { متغير س = 5 + 3\nاطبع(س) }";

    let snap1 = PipelineSnapshot::from_source(source);
    let snap2 = PipelineSnapshot::from_source(source);
    let snap3 = PipelineSnapshot::from_source(source);

    assert!(snap1.equivalent_to(&snap2), "Run 1 != Run 2");
    assert!(snap1.equivalent_to(&snap3), "Run 1 != Run 3");
}

#[test]
fn differential_empty_program_stable() {
    let snap1 = PipelineSnapshot::from_source("");
    let snap2 = PipelineSnapshot::from_source("");

    assert!(
        snap1.equivalent_to(&snap2),
        "Empty program not deterministic"
    );
}

#[test]
fn differential_comments_dont_affect_semantics() {
    let source_a = "دالة اختبار() { متغير س = 5\nارجع س }";
    let source_b = "// تعليق\nدالة اختبار() { متغير س = 5\n// تعليق آخر\nارجع س }";

    let snap_a = PipelineSnapshot::from_source(source_a);
    let snap_b = PipelineSnapshot::from_source(source_b);

    assert!(
        snap_a.equivalent_to(&snap_b),
        "Comments should not affect semantics: {:?} vs {:?}",
        snap_a,
        snap_b
    );
}
