//! Qamar Compilation - Compile to executable

use std::process::Command;

/// Compile an LLVM module to an executable file
///
/// This uses Clang for compiling LLVM IR and MinGW for linking
pub fn compile_to_exe(ir_code: &str, output_path: &str, optimize: bool) -> Result<(), String> {
    // Write IR to a temp file
    let current_dir =
        std::env::current_dir().map_err(|e| format!("Failed to get current dir: {}", e))?;
    let full_ir_path = current_dir.join(format!("{}.ll", output_path));
    let ir_path = full_ir_path.to_string_lossy().to_string();
    std::fs::write(&ir_path, ir_code).map_err(|e| format!("Failed to write IR file: {}", e))?;

    // Use clang from LLVM path for compiling IR
    let llvm_path = "a:\\wtd\\wtd\\clang+llvm-18.1.0-x86_64-pc-windows-msvc\\clang+llvm-18.1.0-x86_64-pc-windows-msvc\\bin";
    let _clang_path = format!("{}/clang.exe", llvm_path);

    // Use w64devkit paths for linking
    let w64devkit_path = "a:\\wtd\\wtd\\w64devkit";
    let mingw_gcc = format!("{}/bin/gcc.exe", w64devkit_path);
    let w64devkit_lib = format!("{}/lib", w64devkit_path);

    // Compile runtime.c to object file using w64devkit's GCC
    let runtime_c_path = "a:\\wtd\\wtd\\src\\qamar\\runtime.c";
    let runtime_obj_path = format!("{}_runtime.obj", output_path);

    let mut runtime_compile_cmd = Command::new(&mingw_gcc);
    runtime_compile_cmd
        .arg("-c")
        .arg(runtime_c_path)
        .arg("-o")
        .arg(&runtime_obj_path)
        .arg("-fno-stack-protector")
        .arg("-O2")
        .arg("-w")
        .arg("-B")
        .arg(format!("{}/bin", w64devkit_path));

    let output = runtime_compile_cmd
        .output()
        .map_err(|e| format!("Failed to compile runtime: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Runtime compilation failed: {}", stderr));
    }

    // Compile LLVM IR to object file using llc
    let obj_path = format!("{}.obj", output_path);

    // Use llc.exe to compile LLVM IR to object file
    let llc_path = llvm_path.to_string() + "/llc.exe";
    let mut llc_cmd = Command::new(&llc_path);
    llc_cmd
        .arg(&ir_path)
        .arg("-o")
        .arg(&obj_path)
        .arg("--filetype=obj");

    // Add optimization if requested
    if optimize {
        llc_cmd.arg("-O2");
    }

    let output = llc_cmd
        .output()
        .map_err(|e| format!("Failed to compile IR with llc: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("LL IR compilation failed: {}\n{}", stderr, stdout));
    }

    // Now link using MinGW GCC from w64devkit
    let full_out_path = current_dir.join(output_path);
    let out_path_str = full_out_path.to_string_lossy().to_string();
    let full_runtime_path = current_dir.join(&runtime_obj_path);
    let runtime_path_str = full_runtime_path.to_string_lossy().to_string();

    let mut link_cmd = Command::new(&mingw_gcc);
    link_cmd
        .arg("-B")
        .arg(format!("{}/bin", w64devkit_path))
        .arg("-o")
        .arg(&out_path_str)
        .arg(&obj_path)
        .arg(&runtime_path_str)
        .arg("-static")
        .arg("-Wl,--whole-archive")
        .arg("-Wl,--no-whole-archive")
        .arg("-Wl,--defsym,__chkstk=___chkstk")
        .arg("-u")
        .arg("print_i64")
        .arg("-u")
        .arg("print_str")
        .arg("-u")
        .arg("print_double")
        .arg("-L")
        .arg(&w64devkit_lib)
        .arg("-lgcc")
        .arg("-lmsvcrt")
        .arg("-lkernel32")
        .arg("-luser32")
        .arg("-lshell32");

    if optimize {
        link_cmd.arg("-O2");
    }

    let output = link_cmd
        .output()
        .map_err(|e| format!("Failed to run GCC for linking: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("GCC linking failed: {}\n{}", stderr, stdout));
    }

    // Clean up temp files (commented out for debugging)
    // let _ = std::fs::remove_file(&ir_path);
    // let _ = std::fs::remove_file(&obj_path);
    // let _ = std::fs::remove_file(&runtime_obj_path);

    Ok(())
}


/// Run the compiled executable and return its output
pub fn run_exe(exe_path: &str) -> Result<String, String> {
    // Get current directory and create full path
    let current_dir =
        std::env::current_dir().map_err(|e| format!("Failed to get current dir: {}", e))?;
    let full_path = current_dir.join(exe_path);
    let full_path_str = full_path.to_string_lossy().to_string();

    let output = std::process::Command::new(&full_path_str)
        .output()
        .map_err(|e| format!("Failed to run executable: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() {
        return Err(format!(
            "Executable failed with status: {}\nstdout: {}\nstderr: {}",
            output.status, stdout, stderr
        ));
    }

    Ok(stdout)
}
