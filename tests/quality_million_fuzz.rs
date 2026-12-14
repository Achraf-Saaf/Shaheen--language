use shahin::arena_to_mir::ArenaToMir;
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

// ── Xorshift PRNG per-thread (seedable for reproducibility) ─────────────────
struct SimpleRng {
    state: u64,
}
impl SimpleRng {
    fn new(seed: u64) -> Self {
        SimpleRng {
            state: if seed == 0 { 0x9E3779B97F4A7C15 } else { seed },
        }
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }
    fn range(&mut self, a: usize, b: usize) -> usize {
        let r = (b - a) as u64;
        a + (self.next_u64() % r) as usize
    }
    fn pick<'a, T>(&mut self, arr: &'a [T]) -> &'a T {
        &arr[self.range(0, arr.len())]
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.next_u64() % (n as u64) == 0
    }
}

// ── Generation of small Shahin programs ─────────────────────────────────────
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
const OPS: &[&str] = &["+", "-", "*", "/", ">", "<", "==", "!="];

fn gen_expr(r: &mut SimpleRng, depth: usize) -> String {
    if depth >= 3 {
        match r.range(0, 5) {
            0 => r.range(0, 1000).to_string(),
            1 => r.pick(&["صحيح", "خطأ"]).to_string(),
            2 => r.pick(ARABIC_VARS).to_string(),
            3 => format!("\"{}\"", r.pick(&["مرحبا", "شاهين", "اختبار"])),
            _ => format!("[{}, {}, {}]", r.range(0, 9), r.range(0, 9), r.range(0, 9)),
        }
    } else {
        match r.range(0, 8) {
            0 => {
                let op = r.pick(OPS);
                format!(
                    "({} {} {})",
                    gen_expr(r, depth + 1),
                    op,
                    gen_expr(r, depth + 1)
                )
            }
            1 => format!("(!{})", gen_expr(r, depth + 1)),
            2 => format!(
                "{}({}, {})",
                r.pick(ARABIC_FUNCS),
                gen_expr(r, depth + 1),
                gen_expr(r, depth + 1)
            ),
            3 => r.range(0, 10000).to_string(),
            4 => r.pick(ARABIC_VARS).to_string(),
            5 => format!(
                "نقطة {{ س: {}, ص: {} }}",
                gen_expr(r, depth + 1),
                gen_expr(r, depth + 1)
            ),
            6 => format!("(صحيح && {})", gen_expr(r, depth + 1)),
            _ => format!("(خطأ || {})", gen_expr(r, depth + 1)),
        }
    }
}

fn gen_stmt(r: &mut SimpleRng, depth: usize) -> String {
    if depth >= 3 {
        return if r.one_in(2) {
            format!("    متغير {} = {};\n", r.pick(ARABIC_VARS), gen_expr(r, 0))
        } else {
            format!("    أعد {};\n", gen_expr(r, 0))
        };
    }
    match r.range(0, 10) {
        0 => format!("    متغير {} = {};\n", r.pick(ARABIC_VARS), gen_expr(r, 0)),
        1 => {
            let v = r.pick(ARABIC_VARS);
            format!("    {} = {};\n", v, gen_expr(r, 0))
        }
        2 => format!(
            "    إذا ({}) {{\n{}}}    وإلا {{\n    {}    }}\n",
            gen_expr(r, 0),
            gen_stmt(r, depth + 1),
            gen_stmt(r, depth + 1)
        ),
        3 => format!(
            "    بينما ({}) {{\n    {}}}\n",
            gen_expr(r, 0),
            gen_stmt(r, depth + 1)
        ),
        4 => format!(
            "    لكل {} من {} إلى {} {{\n    {}}}\n",
            r.pick(ARABIC_VARS),
            r.range(0, 5),
            r.range(6, 20),
            gen_stmt(r, depth + 1)
        ),
        5 => format!("    اطبع({});\n", gen_expr(r, 0)),
        6 => format!("    {{\n    {}    }}\n", gen_stmt(r, depth + 1)),
        7 => format!(
            "    متغير {} = |س| {{ {} }};\n",
            r.pick(ARABIC_VARS),
            gen_expr(r, 0)
        ),
        8 => format!(
            "    طابق ({}) {{ أحمر => {{ {} }} أخضر => {{ {} }} _ => {{}} }}\n",
            r.pick(ARABIC_VARS),
            gen_stmt(r, depth + 1),
            gen_stmt(r, depth + 1)
        ),
        _ => format!("    أعد {};\n", gen_expr(r, 0)),
    }
}

fn gen_program(r: &mut SimpleRng, funcs: usize) -> String {
    let mut s = String::with_capacity(4096);
    if r.one_in(4) {
        s.push_str("هيكل نقطة { س: عدد, ص: عدد }\n");
    }
    if r.one_in(6) {
        s.push_str("لون أحمر | أخضر | أزرق\n");
    }
    for fi in 0..funcs {
        let params = if r.one_in(2) {
            format!("س: عدد, ص: عدد")
        } else if r.one_in(2) {
            String::new()
        } else {
            format!("ق: عدد")
        };
        let ret = if r.one_in(3) { " كـ عدد" } else { "" };
        s.push_str(&format!("دالة func{}({}){} {{\n", fi, params, ret));
        let stmts = r.range(1, 6);
        for _ in 0..stmts {
            s.push_str(&gen_stmt(r, 0));
        }
        if r.one_in(2) {
            s.push_str("    أعد 0;\n");
        }
        s.push_str("}\n");
    }
    s
}

// ── Pipeline stages with panic safety ───────────────────────────────────────
#[derive(Copy, Clone)]
enum Stage {
    LexerParser,
    ThroughSemantic,
    FullMIR,
}

fn run_stage(src: &str, stage: Stage) -> Result<(), String> {
    let lexer = Lexer::new(src);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Ok(());
    }
    if matches!(stage, Stage::LexerParser) {
        return Ok(());
    }

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    if !sema.valid {
        return Ok(());
    }
    if matches!(stage, Stage::ThroughSemantic) {
        return Ok(());
    }

    let mut a2m = ArenaToMir::new(&sema);
    let (_mir, mir_errors) = a2m.generate_mir(&arena, &sema, root);
    if !mir_errors.is_empty() {
        return Ok(());
    }
    Ok(())
}

fn safe_run(src: String, stage: Stage) -> Result<(), String> {
    match std::panic::catch_unwind(|| run_stage(&src, stage)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(e),
        Err(payload) => {
            let msg = payload
                .downcast_ref::<String>()
                .map(|s| s.clone())
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "UNKNOWN PANIC".into());
            Err(format!("ICE/CRASH: {}", msg))
        }
    }
}

// ── Per-thread worker ───────────────────────────────────────────────────────
struct FuzzCounters {
    total: AtomicUsize,
    crashes: AtomicUsize,
    expected_errors: AtomicUsize,
}

fn worker(
    thread_id: usize,
    iters: usize,
    stage: Stage,
    counters: Arc<FuzzCounters>,
    first_crash: Arc<std::sync::Mutex<Option<(String, String)>>>,
) {
    let mut rng = SimpleRng::new(
        (thread_id as u64)
            .wrapping_mul(0x9E3779B9)
            .wrapping_add(0x12345678),
    );
    let mut crashes_local = 0usize;
    let mut errs_local = 0usize;

    for i in 0..iters {
        let funcs = match &stage {
            Stage::LexerParser => rng.range(1, 6),
            Stage::ThroughSemantic => rng.range(1, 4),
            Stage::FullMIR => rng.range(1, 3),
        };
        let prog = gen_program(&mut rng, funcs);
        match safe_run(prog.clone(), stage) {
            Ok(()) => {}
            Err(e) => {
                if e.starts_with("ICE/CRASH") {
                    crashes_local += 1;
                    if crashes_local == 1 {
                        let mut guard = first_crash.lock().unwrap();
                        if guard.is_none() {
                            *guard = Some((e, prog));
                        }
                    }
                } else {
                    errs_local += 1;
                }
            }
        }
        if (i + 1) % 25000 == 0 && thread_id == 0 {
            println!(
                "  [t{}] Progress: {}/{} iters (crashes={}, err={})",
                thread_id,
                counters.total.load(Ordering::Relaxed),
                iters * num_cpus::get(),
                counters.crashes.load(Ordering::Relaxed),
                counters.expected_errors.load(Ordering::Relaxed)
            );
        }
    }

    counters.total.fetch_add(iters, Ordering::SeqCst);
    counters.crashes.fetch_add(crashes_local, Ordering::SeqCst);
    counters
        .expected_errors
        .fetch_add(errs_local, Ordering::SeqCst);
}

fn run_parallel(
    name: &str,
    total: usize,
    stage: Stage,
) -> (usize, usize, usize, u128, Option<(String, String)>) {
    println!("\n╔══════════════════════════════════════════════════════════════╗");
    println!("║  FUZZ PHASE: {:<47}║", name);
    println!("║  Total iterations: {:<41}║", total);
    println!("╚══════════════════════════════════════════════════════════════╝");

    let n_threads = num_cpus::get().min(8);
    let per_thread = total / n_threads;
    let extra = total % n_threads;

    let counters = Arc::new(FuzzCounters {
        total: AtomicUsize::new(0),
        crashes: AtomicUsize::new(0),
        expected_errors: AtomicUsize::new(0),
    });
    let first_crash: Arc<std::sync::Mutex<Option<(String, String)>>> =
        Arc::new(std::sync::Mutex::new(None));

    let start = Instant::now();
    let mut handles = Vec::with_capacity(n_threads);
    for t in 0..n_threads {
        let iters = per_thread + (if t < extra { 1 } else { 0 });
        let c = counters.clone();
        let fc = first_crash.clone();
        let st = stage;
        handles.push(thread::spawn(move || worker(t, iters, st, c, fc)));
    }
    for h in handles {
        h.join().unwrap();
    }
    let ms = start.elapsed().as_millis();

    let total_done = counters.total.load(Ordering::SeqCst);
    let crashes = counters.crashes.load(Ordering::SeqCst);
    let errs = counters.expected_errors.load(Ordering::SeqCst);
    let crash = first_crash.lock().unwrap().take();
    let rate = if ms > 0 {
        (total_done as u128 * 1000) / ms
    } else {
        0
    };
    println!(
        "  Result: {} iters, CRASHES={}, expected-errors={}, rate={}/s, time={}ms",
        total_done, crashes, errs, rate, ms
    );
    (total_done, crashes, errs, ms, crash)
}

#[test]
fn fuzz_ten_million_programs_no_ice() {
    // Phase A: 9M Lexer+Parser (fast, catches lexer/parser ICEs)
    let (ta, ca, ea, ma, cra) =
        run_parallel("Lexer+Parser Phase (9M)", 9_000_000, Stage::LexerParser);
    // Phase B: 900K through Semantic (catches convert/normalize/semantic ICEs)
    let (tb, cb, eb, mb, crb) = run_parallel(
        "Full Semantic Phase (900K)",
        900_000,
        Stage::ThroughSemantic,
    );
    // Phase C: 100K full MIR pipeline (catches ArenaToMir ICEs)
    let (tc, cc, ec, mc, crc) = run_parallel("Full Pipeline → MIR (100K)", 100_000, Stage::FullMIR);

    let total = ta + tb + tc;
    let total_crashes = ca + cb + cc;
    let total_errs = ea + eb + ec;
    let total_ms = ma + mb + mc;

    println!("\n═══════════════════════════════════════════════════════════════");
    println!("  📊 TEN-MILLION-PROGRAM FUZZING SUMMARY");
    println!("═══════════════════════════════════════════════════════════════");
    println!("  Total programs   : {}", total);
    println!(
        "  Expected errors  : {} (compiler diagnostics — OK)",
        total_errs
    );
    println!("  ⛔ CRASHES / ICE  : {}  ← MUST BE 0", total_crashes);
    println!(
        "  Total time       : {} ms ({:.1} s)",
        total_ms,
        total_ms as f64 / 1000.0
    );
    println!(
        "  Avg throughput   : {} programs / sec",
        if total_ms > 0 {
            (total as u128 * 1000) / total_ms
        } else {
            0
        }
    );
    println!("═══════════════════════════════════════════════════════════════");

    for (name, c) in [("PhaseA", cra), ("PhaseB", crb), ("PhaseC", crc)] {
        if let Some((msg, prog)) = c {
            println!(
                "\n  ⛔ FIRST CRASH IN [{}]: {}\n  Reproducer:\n{}",
                name, msg, prog
            );
        }
    }

    assert_eq!(
        total_crashes, 0,
        "⛔ FUZZING FAILED: {} compiler crashes/ICEs detected across {} programs!",
        total_crashes, total
    );
    assert!(
        total >= 9_999_999,
        "Not enough fuzz iterations completed: {}",
        total
    );
}
