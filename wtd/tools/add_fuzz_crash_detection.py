#!/usr/bin/env python3
"""Add crash classification and hang detection to the Shahin fuzzer."""
import io

path = "src/fuzzer.rs"
with io.open(path, "r", encoding="utf-8", newline="") as f:
    content = f.read()

# --- 1. Add FuzzOutcome enum and classification helpers after the imports ---
anchor = "use crate::semantic_arena::SemanticArena;\n"
if "FuzzOutcome" not in content:
    addition = '''use crate::semantic_arena::SemanticArena;

/// Classification of a fuzzing result by compiler stage
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuzzStage {
    Lexer,
    Parser,
    Semantic,
    MIR,
    LLVM,
    Runtime,
    Arena,
    General,
}

/// Outcome of a single fuzz iteration with crash classification
#[derive(Debug, Clone)]
pub struct FuzzOutcome {
    pub crashed: bool,
    pub hang: bool,
    pub stage: FuzzStage,
    pub message: String,
}

impl FuzzOutcome {
    pub fn ok() -> Self {
        FuzzOutcome { crashed: false, hang: false, stage: FuzzStage::General, message: String::new() }
    }
    pub fn crash(stage: FuzzStage, message: impl Into<String>) -> Self {
        FuzzOutcome { crashed: true, hang: false, stage, message: message.into() }
    }
    pub fn hang() -> Self {
        FuzzOutcome { crashed: false, hang: true, stage: FuzzStage::Runtime, message: "timeout".into() }
    }
    pub fn stage_name(&self) -> &'static str {
        match self.stage {
            FuzzStage::Lexer => "Lexer",
            FuzzStage::Parser => "Parser",
            FuzzStage::Semantic => "Semantic",
            FuzzStage::MIR => "MIR",
            FuzzStage::LLVM => "LLVM",
            FuzzStage::Runtime => "Runtime",
            FuzzStage::Arena => "Arena",
            FuzzStage::General => "General",
        }
    }
}

'''
    content = content.replace(anchor, addition, 1)

# --- 2. Add a timeout wrapper + classified test_compile ---
marker = "/// Run full compilation pipeline on a source code string and capture any crashes"
idx = content.index(marker)
# Insert the new functions before the marker
insertion = '''/// Run full compilation pipeline with hang detection (timeout) and crash classification.
/// Runs the compile in a separate thread with a watchdog timeout (default 10s).
pub fn test_compile_with_timeout(source: &str, timeout_ms: u64) -> FuzzOutcome {
    use std::sync::mpsc;
    use std::time::Duration;

    let src = source.to_string();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let result = test_compile(&src);
        let stage = classify_crash_message(&result);
        let _ = tx.send(FuzzOutcome::crash(stage, result.unwrap_or_default()));
    });

    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(_) => {
            let _ = handle.join();
            FuzzOutcome::ok()
        }
        Err(_) => {
            // Hang detected - kill the thread
            // Note: we cannot forcibly kill a thread in Rust, but we can abandon it.
            // The thread will be dropped when the process exits. For in-process fuzzing
            // this bounds the hang to the timeout period.
            let _ = handle.thread().id();
            FuzzOutcome::hang()
        }
    }
}

/// Classify a crash message into a compiler stage based on panic message content.
fn classify_crash_message(result: &Result<(), String>) -> FuzzStage {
    match result {
        Ok(_) => FuzzStage::General,
        Err(msg) => {
            let m = msg.to_lowercase();
            if m.contains("lexer") || m.contains("مفرد") || m.contains("token") {
                FuzzStage::Lexer
            } else if m.contains("parser") || m.contains("نحوي") || m.contains("parse") {
                FuzzStage::Parser
            } else if m.contains("semantic") || m.contains("دلالي") || m.contains("type check") {
                FuzzStage::Semantic
            } else if m.contains("mir") || m.contains("arena_to_mir") || m.contains("ast_to_mir") {
                FuzzStage::MIR
            } else if m.contains("llvm") || m.contains("ir_gen") || m.contains("mir_to_ir") {
                FuzzStage::LLVM
            } else if m.contains("arena") || m.contains("convert") || m.contains("semantic_arena") {
                FuzzStage::Arena
            } else if m.contains("runtime") || m.contains("segfault") || m.contains("abort") {
                FuzzStage::Runtime
            } else {
                FuzzStage::General
            }
        }
    }
}

'''
content = content[:idx] + insertion + content[idx:]

# --- 3. Update run_fuzz_with_options to use classification and count hangs ---
old_loop_start = "    let mut rng = SimpleRng::new(1337);\n    let mut crash_count = 0;"
new_loop_start = """    let mut rng = SimpleRng::new(1337);
    let mut crash_count = 0;
    let mut hang_count = 0;
    let mut stage_counts = std::collections::HashMap::new();"""
content = content.replace(old_loop_start, new_loop_start, 1)

old_match = """        let program = generate_random_program(&mut rng);
        match test_compile(&program) {
            Ok(_) => {
                if i % (iterations / 10).max(1) == 0 {
                    print!(".");
                    std::io::Write::flush(&mut std::io::stdout()).unwrap();
                }
            }
            Err(panic_msg) => {
                crash_count += 1;
                println!("\\n❌ Crash detected at iteration {}!", i);
                println!("--- PANIC ---");
                println!("{}", panic_msg);
                println!("--- SOURCE CODE ---");
                println!("{}", program);
                println!("-------------------");

                // Save crash to file
                if save_crashes {
                    let crash_path = format!("{}/crash_{}.sha", crash_dir, i);
                    let _ = fs::write(&crash_path, &program);
                    println!("Saved crash to: {}", crash_path);
                }
            }
        }"""
new_match = """        let program = generate_random_program(&mut rng);
        let outcome = test_compile_with_timeout(&program, 10_000);
        if !outcome.crashed && !outcome.hang {
            if i % (iterations / 10).max(1) == 0 {
                print!(".");
                std::io::Write::flush(&mut std::io::stdout()).unwrap();
            }
        } else {
            let kind = if outcome.hang { "HANG" } else { "CRASH" };
            crash_count += 1;
            if outcome.hang { hang_count += 1; }
            *stage_counts.entry(outcome.stage_name().to_string()).or_insert(0) += 1;
            println!("\\n❌ {} detected at iteration {}! (stage: {})", kind, i, outcome.stage_name());
            println!("--- PANIC ---");
            println!("{}", outcome.message);
            println!("--- SOURCE CODE ---");
            println!("{}", program);
            println!("-------------------");

            // Save crash to file
            if save_crashes {
                let crash_path = format!("{}/crash_{}.sha", crash_dir, i);
                let _ = fs::write(&crash_path, &program);
                println!("Saved crash to: {}", crash_path);
            }
        }"""
content = content.replace(old_match, new_match, 1)

old_end = """    println!();
    if crash_count == 0 {
        println!("✅ Fuzzing finished: 0 crashes found out of {} programs generated.", iterations);
    } else {
        println!("❌ Fuzzing finished: {}/{} programs crashed.", crash_count, iterations);
    }
}"""
new_end = """    println!();
    if crash_count == 0 {
        println!("✅ Fuzzing finished: 0 crashes found out of {} programs generated.", iterations);
    } else {
        println!("❌ Fuzzing finished: {}/{} programs crashed ({} hangs).", crash_count, iterations, hang_count);
        println!("   Stage breakdown:");
        let mut stages: Vec<_> = stage_counts.iter().collect();
        stages.sort_by(|a, b| b.1.cmp(a.1));
        for (stage, count) in stages {
            println!("     - {}: {}", stage, count);
        }
    }
}"""
content = content.replace(old_end, new_end, 1)

with io.open(path, "w", encoding="utf-8", newline="\n") as f:
    f.write(content)

print("SUCCESS: crash classification and hang detection added to fuzzer.rs")
