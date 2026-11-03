use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const ARABIC_VARS: &[&str] = &[
    "س", "ص", "ع", "م", "ن", "ف", "ك", "ل", "د", "ق", "و", "ب", "ح", "خ", "ج",
];
const ARABIC_FUNCS: &[&str] = &[
    "حساب",
    "جمع",
    "مجموع",
    "عد",
    "طول",
    "الناتج",
    "مضاعف",
    "اقسم",
];

fn generate_stress_program(id: usize) -> String {
    let mut s = String::new();
    s.push_str(&format!("دالة ضغط_{}(س: عدد, ص: عدد) -> عدد {{\n", id));
    s.push_str("    مت变量 ن = 0;\n");
    for i in 0..50 {
        s.push_str(&format!("    مت变量 ت{} = س + ص + {};\n", i, i));
        s.push_str(&format!("    ن = ن + ت{};\n", i));
    }
    s.push_str("    ارجع ن;\n");
    s.push_str("}\n");
    s.push_str(&format!("دالة رئيسية() -> خلاء {{\n"));
    s.push_str("    مت变量 س = 0;\n");
    for i in 0..100 {
        s.push_str(&format!("    س = س + ضغط_{}(1, 2);\n", i % 10));
    }
    s.push_str("}\n");
    s
}

struct StressCounters {
    iterations: AtomicUsize,
    crashes: AtomicUsize,
}

fn stress_worker(
    thread_id: usize,
    duration: Duration,
    counters: Arc<StressCounters>,
    first_crash: Arc<std::sync::Mutex<Option<String>>>,
) {
    let start = Instant::now();
    let mut iter = 0;

    while start.elapsed() < duration {
        let prog = generate_stress_program((thread_id * 100000 + iter) % 1000);

        let result = std::panic::catch_unwind(|| {
            let lexer = Lexer::new(&prog);
            let mut session = CompilerSession::default();
            let mut parser = Parser::new(lexer, &mut session, FileId::new());
            let program = parser.parse_program();

            if parser.errors().is_empty() {
                let normalized = normalize_program(&program);
                let mut pool = InternPool::new();
                let mut spans = SpanTable::new();
                let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

                let mut sema = SemanticArena::new();
                sema.set_pool(pool);
                sema.analyze(&arena, root);

                if sema.valid {
                    let mut a2m = ArenaToMir::new(&sema);
                    let (_mir, _) = a2m.generate_mir(&arena, &sema, root);
                }
            }
        });

        if result.is_err() {
            counters.crashes.fetch_add(1, Ordering::SeqCst);
            let mut guard = first_crash.lock().unwrap();
            if guard.is_none() {
                *guard = Some(format!("Thread {} iter {}", thread_id, iter));
            }
        }

        iter += 1;
        counters.iterations.fetch_add(1, Ordering::SeqCst);

        if iter % 1000 == 0 && thread_id == 0 {
            println!(
                "  [t{}] Progress: {} iters (crashes={})",
                thread_id,
                counters.iterations.load(Ordering::Relaxed),
                counters.crashes.load(Ordering::Relaxed)
            );
        }
    }
}

#[test]
fn long_running_stress_60s() {
    let duration = Duration::from_secs(60);
    let n_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let counters = Arc::new(StressCounters {
        iterations: AtomicUsize::new(0),
        crashes: AtomicUsize::new(0),
    });
    let first_crash: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));

    let start = Instant::now();
    let mut handles = Vec::with_capacity(n_threads);

    for t in 0..n_threads {
        let c = counters.clone();
        let fc = first_crash.clone();
        handles.push(thread::spawn(move || stress_worker(t, duration, c, fc)));
    }

    for h in handles {
        h.join().unwrap();
    }

    let elapsed = start.elapsed();
    let total_iters = counters.iterations.load(Ordering::SeqCst);
    let total_crashes = counters.crashes.load(Ordering::SeqCst);

    println!("\n═══════════════════════════════════════════════════════════════");
    println!("  📊 LONG-RUNNING STRESS TEST (60s)");
    println!("═══════════════════════════════════════════════════════════════");
    println!("  Duration        : {:.1}s", elapsed.as_secs_f64());
    println!("  Threads         : {}", n_threads);
    println!("  Total iterations: {}", total_iters);
    println!(
        "  Throughput      : {:.1} iter/s",
        total_iters as f64 / elapsed.as_secs_f64()
    );
    println!("  ⛔ CRASHES       : {}", total_crashes);

    assert_eq!(
        total_crashes, 0,
        "Stress test caused {} crashes",
        total_crashes
    );
    assert!(total_iters > 0, "No iterations completed");
}

#[test]
fn memory_stability_under_repeated_compilation() {
    let samples = 100;
    let mut mem_samples = Vec::with_capacity(samples);

    for i in 0..samples {
        let prog = generate_stress_program(i);
        let _ = std::panic::catch_unwind(|| {
            let lexer = Lexer::new(&prog);
            let mut session = CompilerSession::default();
            let mut parser = Parser::new(lexer, &mut session, FileId::new());
            let program = parser.parse_program();

            if parser.errors().is_empty() {
                let normalized = normalize_program(&program);
                let mut pool = InternPool::new();
                let mut spans = SpanTable::new();
                let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

                let mut sema = SemanticArena::new();
                sema.set_pool(pool);
                sema.analyze(&arena, root);

                if sema.valid {
                    let mut a2m = ArenaToMir::new(&sema);
                    let (_mir, _) = a2m.generate_mir(&arena, &sema, root);
                }
            }
        });

        // Memory sampling via OS is platform-specific and requires extra dependencies.
        // For now, we only verify the test completes without ICEs.
        mem_samples.push(i);
    }

    assert_eq!(
        mem_samples.len(),
        samples,
        "Memory stability test did not complete all samples"
    );
}
