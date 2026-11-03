use std::fs;
use std::process::Command;

fn compile_and_run_mode(source: &str, use_arena: bool) -> String {
    let dir = tempfile::tempdir().expect("create isolated compiler workspace");
    let source_path = dir.path().join("case.sha");
    fs::write(&source_path, source).expect("write Shahin source");

    let compiler = env!("CARGO_BIN_EXE_shahin");
    let mut command = Command::new(compiler);
    command.arg("--dump-gate-report");
    if use_arena {
        command.arg("--arena");
    }
    let compile = command
        .arg(&source_path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn Shahin compiler");

    assert!(
        compile.status.success(),
        "compiler rejected or failed to link the source\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );

    let executable = dir.path().join("output.exe");
    assert!(
        executable.is_file(),
        "compiler reported success without output.exe"
    );

    let run = Command::new(&executable)
        .current_dir(dir.path())
        .output()
        .expect("run generated executable");
    assert!(
        run.status.success(),
        "generated program failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );

    String::from_utf8_lossy(&run.stdout).trim().to_owned()
}

fn compile_and_run(source: &str) -> String {
    compile_and_run_mode(source, false)
}

fn compile_and_run_arena(source: &str) -> String {
    compile_and_run_mode(source, true)
}

#[test]
fn unannotated_value_return_is_inferred_and_kept_in_the_llvm_abi() {
    let stdout = compile_and_run("دالة جمع(س, ص) {\n    ارجع س + ص\n}\nاطبع(جمع(5, 3))\n");

    assert_eq!(stdout, "8");
}

#[test]
fn unannotated_function_without_value_return_remains_void() {
    let stdout = compile_and_run("دالة تحية() {\n    اطبع(\"ok\")\n}\nتحية()\n");

    assert_eq!(stdout, "ok");
}

#[test]
fn arena_generic_value_return_uses_one_sanitized_symbol_and_concrete_abi_type() {
    let stdout =
        compile_and_run_arena("دالة جمع(س, ص) {\n    ارجع س + ص\n}\nاطبع_عدد(جمع(5, 3))\n");

    assert_eq!(stdout, "8");
}

#[test]
fn forward_call_uses_the_inferred_return_type() {
    let stdout = compile_and_run("اطبع(جمع(5, 3))\nدالة جمع(س, ص) {\n    ارجع س + ص\n}\n");

    assert_eq!(stdout, "8");
}
