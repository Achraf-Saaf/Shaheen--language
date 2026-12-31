use std::path::PathBuf;

#[test]
fn compile_to_exe_output_name_is_os_specific() {
    let dir = std::env::temp_dir().join("shahin_output_name_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let base = dir.join("output");
    let base_str = base.to_string_lossy().to_string();
    let ir = "define i32 @main() {\nentry:\n  ret i32 0\n}\n";
    shahin::qamar::compile::compile_to_exe(ir, &base_str, false)
        .expect("compile_to_exe must succeed");
    let expected: PathBuf = if cfg!(target_os = "windows") {
        dir.join("output.exe")
    } else {
        dir.join("output")
    };
    assert!(
        expected.exists(),
        "expected output file {} to exist",
        expected.display()
    );
}