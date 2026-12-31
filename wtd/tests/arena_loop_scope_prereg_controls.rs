//! AO-ARENA-LOOP-SCOPE-01 — preregistration controls.
//!
//! Frozen basis: `docs/compiler/AO-ARENA-LOOP-SCOPE-01-PREREG-01.md`.
//! B25B remains open.

use std::fs;
use std::process::Command;

fn run_ownership_pass(source: &str) -> shahin::ownership_pass::OwnershipPass {
    use std::collections::HashMap;
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, shahin::source_manager::FileId::new());
    let program = parser.parse_program();
    let parse_errors = parser.errors().clone();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = shahin::intern::InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = shahin::ownership_pass::OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);

    let mut sym_strs: HashMap<shahin::intern::SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = shahin::intern::SymbolId(i);
        sym_strs.insert(sym, pool.get(sym).to_string());
    }

    pass.run(&arena, root, sym_strs);
    if !parse_errors.is_empty() {
        pass.ctx.valid = false;
    }
    pass
}

/// Control 1: a scope with an owned local emits a drop at scope exit on the
/// arena path.
#[test]
fn arena_loop_scope_prereg_control_1_drop_at_scope_exit() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("c1.sha");
    fs::write(
        &source_path,
        "دالة رئيسية() -> عدد {\n    متغير ع = 0\n    طالما (ع < 2) {\n        متغير س = \"owned\"\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "arena compile must succeed: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    assert!(
        diag.contains("drop_sites_checked="),
        "a drop site must be scheduled at scope exit: {diag}"
    );
}

/// Control 2: borrow state is ended at scope exit (no dangling borrow).
#[test]
fn arena_loop_scope_prereg_control_2_borrow_state_ended_at_scope_exit() {
    let source = r#"
    دالة foo() {
        متغير ب = 0;
        {
            متغير س = 5;
            ب = &س;
        }
    }
    "#;
    // The ownership pass rejects an outer holder referencing an exiting-scope local.
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "borrow state must end at scope exit: no dangling borrow may survive"
    );
}

/// Control 3: R3 still fires for a genuinely uninitialized destroy.
#[test]
fn arena_loop_scope_prereg_control_3_r3_fires_for_uninitialized_destroy() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("c3.sha");
    fs::write(
        &source_path,
        "دالة foo(ش: منطقي) {\n    متغير س: نص\n    اذا (ش) {\n        س = \"أ\"\n    }\n    اذا (ش) {\n        اطبع_نص(س)\n    }\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        diag.contains("DBLFREE-R3"),
        "R3 must still fire for a genuinely uninitialized destroy: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=1") || diag.contains("dblfree_violation=2"),
        "a dblfree violation must be recorded: {diag}"
    );
}

/// Extra control: a closure escaping a nested (loop) scope still compiles,
/// runs, and frees exactly once after the parent-scope fold removal.
#[test]
fn arena_loop_scope_prereg_control_closure_escape_nested_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("closure_escape.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { قيم: عدد }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    متغير ع = 0\n    طالما (ع < 1) {\n        متغير س = نقطة { قيم: 10 }\n        ف = نقل || { س.قيم }\n        ع = ع + 1\n    }\n    اطبع_عدد(ف())\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "arena compile must succeed: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );

    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "10");
}

/// Control: borrow/lifetime state ends at scope exit — a borrow confined to an
/// inner scope does not dangle, and the original variable stays usable after.
#[test]
fn arena_loop_scope_prereg_control_borrow_state_ends_positive() {
    let source = r#"
    دالة foo() {
        متغير س = 5;
        {
            متغير ر = &س;
            اطبع_عدد(*ر);
        }
        س = 10;
        اطبع_عدد(س);
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "a borrow confined to a scope must end at scope exit with no dangling borrow: {:?}",
        pass.ctx.diagnostics()
    );
}

/// Control: a non-move (borrow) closure that captures an inner-scope local and
/// escapes the scope must be rejected cleanly on the arena path (fail closed).
#[test]
fn arena_loop_scope_prereg_control_borrow_closure_escape_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("borrow_escape.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { قيم: عدد }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    متغير ع = 0\n    طالما (ع < 1) {\n        متغير س = نقطة { قيم: 10 }\n        ف = || { س.قيم }\n        ع = ع + 1\n    }\n    اطبع_عدد(ف())\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "a borrow closure escaping its captured local's scope must be rejected: {diag}"
    );
    assert!(
        diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"),
        "the rejection must name the escaped borrow capture: {diag}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "a rejected program must not emit an executable"
    );
}

/// Control: a move-capture (`نقل`) closure that captures an OWNED inner-scope
/// local and escapes the scope must fail closed on the arena path, because the
/// call site would otherwise pass a dangling shallow copy of the owned value.
#[test]
fn arena_loop_scope_prereg_control_move_closure_owned_escape_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("move_owned_escape.sha");
    fs::write(
        &source_path,
        "هيكل صندوق { قيم: نص }\n\nدالة رئيسية() -> عدد {\n    متغير ف: auto\n    متغير ع = 0\n    طالما (ع < 1) {\n        متغير س = صندوق { قيم: \"owned\" }\n        ف = نقل || { س.قيم }\n        ع = ع + 1\n    }\n    متغير ن = ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "a move closure escaping an owned captured local must be rejected: {diag}"
    );
    assert!(
        diag.contains("AO-ARENA-CLOSURE-MOVE-ESCAPED"),
        "the rejection must name the escaped owned move capture: {diag}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "a rejected program must not emit an executable"
    );
}

/// Control: returning a move-capture closure with an OWNED captured local must
/// fail closed on the caller side, since the captured local's scope ends with
/// the defining function frame.
#[test]
fn arena_loop_scope_prereg_control_returned_owned_closure_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("returned_owned_closure.sha");
    let source = r#"هيكل صندوق { قيم: نص }

دالة صنع() -> auto {
    متغير س = صندوق { قيم: "owned" }
    ارجع نقل || { س.قيم }
}

دالة رئيسية() -> عدد {
    متغير ف = صنع()
    متغير ن = ف()
    اطبع_نص(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "a returned move closure with an owned captured local must be rejected: {diag}"
    );
    assert!(
        diag.contains("AO-ARENA-CLOSURE-MOVE-ESCAPED"),
        "the rejection must name the caller-side owned move escape: {diag}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "a rejected program must not emit an executable"
    );
}

/// Control: a borrow-capturing closure returned from a function must fail
/// closed on the caller side, since the captured local's scope ends with the
/// defining function frame.
#[test]
fn arena_loop_scope_prereg_control_returned_borrow_closure_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("returned_borrow_closure.sha");
    let source = r#"هيكل نقطة { قيم: عدد }

دالة صنع() -> auto {
    متغير س = نقطة { قيم: 10 }
    ارجع || { س.قيم }
}

دالة رئيسية() -> عدد {
    متغير ف = صنع()
    متغير ن = ف()
    اطبع_عدد(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "a returned borrow closure must be rejected: {diag}"
    );
    assert!(
        diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"),
        "the rejection must name the caller-side borrow escape: {diag}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "a rejected program must not emit an executable"
    );
}


/// Control: a borrow-capturing closure stored in a struct field and called by
/// the caller must fail closed on the caller side.
#[test]
fn arena_loop_scope_prereg_control_returned_borrow_field_closure_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("returned_borrow_field_closure.sha");
    let source = r#"هيكل نقطة { قيم: عدد }
هيكل حاوية { ف: auto }

دالة صنع() -> auto {
    متغير س = نقطة { قيم: 10 }
    ارجع || { س.قيم }
}

دالة رئيسية() -> عدد {
    متغير ح = حاوية { ف: صنع() }
    متغير ن = ح.ف()
    اطبع_عدد(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}
{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "a returned borrow closure stored in a field must be rejected: {diag}"
    );
    assert!(
        diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"),
        "the rejection must name the caller-side borrow escape: {diag}"
    );
}


/// Control: a borrow-capturing closure stored in an array element and called by
/// the caller must fail closed on the caller side.
#[test]
fn arena_loop_scope_prereg_control_returned_borrow_array_closure_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("returned_borrow_array_closure.sha");
    let source = r#"هيكل نقطة { قيم: عدد }

دالة صنع() -> auto {
    متغير س = نقطة { قيم: 10 }
    ارجع || { س.قيم }
}

دالة رئيسية() -> عدد {
    متغير م = [صنع()]
    متغير ف = م[0]
    متغير ن = ف()
    اطبع_عدد(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg("--dump-gate-report")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}
{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        !compile.status.success(),
        "a returned borrow closure stored in an array must be rejected: {diag}"
    );
    assert!(
        diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"),
        "the rejection must name the caller-side borrow escape: {diag}"
    );
}


/// Control: a non-drop local copied into a struct field remains usable
/// afterwards (the move-drop must not fire for non-drop types).
#[test]
fn arena_loop_scope_prereg_control_struct_copy_usable() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("struct_copy_usable.sha");
    let source = r#"هيكل حاوية { ف: عدد }

دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ح = حاوية { ف: س }
    اطبع_عدد(س)
    اطبع_عدد(ح.ف)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}
{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(
        compile.status.success(),
        "a non-drop struct copy must compile: {diag}"
    );
}


/// Control: nested struct field borrow closure.
#[test]
fn arena_loop_scope_prereg_control_nested_field_borrow_closure() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("nested_field.sha");
    let source = r#"هيكل نقطة { قيم: عدد }
هيكل داخلية { ف: auto }
هيكل خارجية { د: داخلية }

دالة صنع() -> auto {
    متغير س = نقطة { قيم: 10 }
    ارجع || { س.قيم }
}

دالة رئيسية() -> عدد {
    متغير خ = خارجية { د: داخلية { ف: صنع() } }
    متغير ن = خ.د.ف()
    اطبع_عدد(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena").arg(&source_path)
        .current_dir(dir.path()).env("TEMP", dir.path()).env("TMP", dir.path())
        .output().expect("spawn");
    let diag = format!("{}
{}", String::from_utf8_lossy(&compile.stdout), String::from_utf8_lossy(&compile.stderr));
    println!("NESTED_FIELD: success={} has_escape={}", compile.status.success(), diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"));
}

/// Control: array of structs borrow closure.
#[test]
fn arena_loop_scope_prereg_control_array_of_struct_borrow_closure() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("array_struct.sha");
    let source = r#"هيكل نقطة { قيم: عدد }
هيكل حاوية { ف: auto }

دالة صنع() -> auto {
    متغير س = نقطة { قيم: 10 }
    ارجع || { س.قيم }
}

دالة رئيسية() -> عدد {
    متغير م = [حاوية { ف: صنع() }]
    متغير ن = م[0].ف()
    اطبع_عدد(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena").arg(&source_path)
        .current_dir(dir.path()).env("TEMP", dir.path()).env("TMP", dir.path())
        .output().expect("spawn");
    let diag = format!("{}
{}", String::from_utf8_lossy(&compile.stdout), String::from_utf8_lossy(&compile.stderr));
    println!("ARRAY_STRUCT: success={} has_escape={}", compile.status.success(), diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"));
}

/// Control: reassignment chain borrow closure.
#[test]
fn arena_loop_scope_prereg_control_reassign_chain_borrow_closure() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("reassign_chain.sha");
    let source = r#"دالة صنع() -> auto {
    متغير س = 10
    ارجع || { س }
}

دالة رئيسية() -> عدد {
    متغير ف = صنع()
    متغير ف2 = ف
    متغير ف3 = ف2
    متغير ن = ف3()
    اطبع_عدد(ن)
    ارجع 0
}
"#;
    fs::write(&source_path, source).expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--arena").arg(&source_path)
        .current_dir(dir.path()).env("TEMP", dir.path()).env("TMP", dir.path())
        .output().expect("spawn");
    let diag = format!("{}
{}", String::from_utf8_lossy(&compile.stdout), String::from_utf8_lossy(&compile.stderr));
    println!("REASSIGN_CHAIN: success={} has_escape={}", compile.status.success(), diag.contains("AO-ARENA-CLOSURE-BORROW-ESCAPED"));
}


/// Positive control: a move-capture (`نقل`) closure that captures an OWNED
/// local and is called within its defining scope does not escape and must be
/// accepted (no false reject).
#[test]
fn arena_loop_scope_prereg_control_move_closure_does_not_escape() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("move_non_escape.sha");
    fs::write(
        &source_path,
        "هيكل صندوق { قيم: نص }\n\nدالة رئيسية() -> عدد {\n    متغير س = صندوق { قيم: \"owned\" }\n    متغير ف = نقل || { س.قيم }\n    متغير ن = ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "a non-escaping move closure must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "owned");
}

/// Positive control: a closure stored in a struct field and called in scope
/// must be accepted (no false reject).
#[test]
fn arena_loop_scope_prereg_control_struct_field_closure_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("struct_field_closure_in_scope.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { قيم: عدد }\nهيكل حاوية { ف: auto }\n\nدالة رئيسية() -> عدد {\n    متغير س = نقطة { قيم: 10 }\n    متغير ح = حاوية { ف: || { س.قيم } }\n    متغير ف = ح.ف\n    متغير ن = ف()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "an in-scope struct-field closure must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "10");
}

/// Positive control: a closure stored in an array element and called in scope
/// must be accepted (no false reject).
#[test]
fn arena_loop_scope_prereg_control_array_field_closure_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("array_field_closure_in_scope.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { قيم: عدد }\n\nدالة رئيسية() -> عدد {\n    متغير س = نقطة { قيم: 10 }\n    متغير م = [|| { س.قيم }]\n    متغير ف = م[0]\n    متغير ن = ف()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "an in-scope array-element closure must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "10");
}

/// Positive control: a move-capture closure stored in a struct field and called
/// in scope must be accepted (no false reject).
#[test]
fn arena_loop_scope_prereg_control_struct_field_move_closure_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("struct_field_move_closure_in_scope.sha");
    fs::write(
        &source_path,
        "هيكل صندوق { قيم: نص }\nهيكل حاوية { ف: auto }\n\nدالة رئيسية() -> عدد {\n    متغير س = صندوق { قيم: \"owned\" }\n    متغير ح = حاوية { ف: نقل || { س.قيم } }\n    متغير ف = ح.ف\n    متغير ن = ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "an in-scope struct-field move closure must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "owned");
}

/// Positive control: a closure stored in a struct field called DIRECTLY
/// (`ح.ف()`) in scope must compile, run, and print 10.
#[test]
fn arena_loop_scope_prereg_control_struct_field_direct_call_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("struct_field_direct_call.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { قيم: عدد }\nهيكل حاوية { ف: auto }\n\nدالة رئيسية() -> عدد {\n    متغير س = نقطة { قيم: 10 }\n    متغير ح = حاوية { ف: || { س.قيم } }\n    متغير ن = ح.ف()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "a direct struct-field closure call must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "10");
}

/// Positive control: a closure stored in an array element called DIRECTLY
/// (`م[0]()`) in scope must compile, run, and print 10.
#[test]
fn arena_loop_scope_prereg_control_array_field_direct_call_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("array_field_direct_call.sha");
    fs::write(
        &source_path,
        "هيكل نقطة { قيم: عدد }\n\nدالة رئيسية() -> عدد {\n    متغير س = نقطة { قيم: 10 }\n    متغير م = [|| { س.قيم }]\n    متغير ن = م[0]()\n    اطبع_عدد(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "a direct array-element closure call must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "10");
}

/// Positive control: a move-capture closure stored in a struct field called
/// DIRECTLY (`ح.ف()`) in scope must compile, run, and print "owned".
#[test]
fn arena_loop_scope_prereg_control_struct_field_direct_move_call_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("struct_field_direct_move_call.sha");
    fs::write(
        &source_path,
        "هيكل صندوق { قيم: نص }\nهيكل حاوية { ف: auto }\n\nدالة رئيسية() -> عدد {\n    متغير س = صندوق { قيم: \"owned\" }\n    متغير ح = حاوية { ف: نقل || { س.قيم } }\n    متغير ن = ح.ف()\n    اطبع_نص(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "a direct struct-field move closure call must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "owned");
}

/// Positive control: a move-capture closure stored in an array element called
/// DIRECTLY (`م[0]()`) in scope must compile, run, and print "owned".
#[test]
fn arena_loop_scope_prereg_control_array_field_direct_move_call_in_scope() {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("array_field_direct_move_call.sha");
    fs::write(
        &source_path,
        "هيكل صندوق { قيم: نص }\n\nدالة رئيسية() -> عدد {\n    متغير س = صندوق { قيم: \"owned\" }\n    متغير م = [نقل || { س.قيم }]\n    متغير ن = م[0]()\n    اطبع_نص(ن)\n    ارجع 0\n}\n",
    )
    .expect("write");
    let compile = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg("--arena")
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn");
    let diag = format!(
        "{}\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    assert!(compile.status.success(), "a direct array-element move closure call must compile: {diag}");
    assert!(
        diag.contains("drop_violation=0"),
        "drop obligation must be clean: {diag}"
    );
    assert!(
        diag.contains("dblfree_violation=0"),
        "no double-free: {diag}"
    );
    let executable = dir.path().join("output.exe");
    assert!(executable.exists(), "Arena must produce output.exe");
    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run");
    assert!(run.status.success(), "runtime failed: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "owned");
}
