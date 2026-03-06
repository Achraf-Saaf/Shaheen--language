//! Qamar Compilation - Compile to executable


use crate::qamar::module::QamarModule;

use std::process::Command;

/// Compile an LLVM module to an executable file
/// 
/// This uses the LLVM tools (llc, lld-link) that come with the LLVM installation
pub fn compile_to_exe(module: &QamarModule, output_path: &str, optimize: bool) -> Result<(), String> {
    // First, generate the LLVM IR file
    let ir_content = module.to_string();
    
    // Use full path to ensure linker can find it
    let current_dir = std::env::current_dir()
        .map_err(|e| format!("Failed to get current dir: {}", e))?;
    let full_ir_path = current_dir.join(format!("{}.ll", output_path));
    let ir_path = full_ir_path.to_string_lossy().to_string();
    std::fs::write(&ir_path, &ir_content)
        .map_err(|e| format!("Failed to write IR file: {}", e))?;
    
    // Find LLVM installation path
    let llvm_path = find_llvm_path()?;
    
    // Compile runtime.c to object file
    let runtime_c_path = "a:\\wtd\\wtd\\src\\qamar\\runtime.c";
    let runtime_obj_path = format!("{}_runtime.obj", output_path);
    let mut runtime_compile_cmd = Command::new(format!("{}/clang.exe", llvm_path));
    runtime_compile_cmd.arg("-c")
        .arg(runtime_c_path)
        .arg("-o").arg(&runtime_obj_path)
        .arg("--target=x86_64-pc-windows-msvc");
        
    let output = runtime_compile_cmd.output()
        .map_err(|e| format!("Failed to run clang for runtime: {}", e))?;
        
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Clang runtime compilation failed: {}", stderr));
    }

    let mut final_ir_path = ir_path.clone();
    
    // Optimize IR if requested
    if optimize {
        let opt_ir_path = format!("{}_opt.ll", output_path);
        let mut opt_cmd = Command::new(format!("{}/opt.exe", llvm_path));
        opt_cmd.arg("-O3")
            .arg("-S") // output as text
            .arg(&ir_path)
            .arg("-o").arg(&opt_ir_path);
            
        let output = opt_cmd.output()
            .map_err(|e| format!("Failed to run opt: {}", e))?;
            
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Opt failed: {}", stderr));
        }
        
        final_ir_path = opt_ir_path;
    }
    
    // Compile to object file using clang (which can compile LLVM IR directly)
    let obj_path = format!("{}.obj", output_path);
    let mut compile_cmd = Command::new(format!("{}/clang.exe", llvm_path));
    compile_cmd.arg("-c")
        .arg(&final_ir_path)
        .arg("-o").arg(&obj_path)
        .arg("--target=x86_64-pc-windows-msvc");
    
    if optimize {
        compile_cmd.arg("-O3");
    }
    
    let output = compile_cmd.output()
        .map_err(|e| format!("Failed to run clang for IR: {}", e))?;
    
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Clang IR compilation failed: {}", stderr));
    }
    
    // Compile runtime.c using MinGW gcc (not clang) to ensure compatible object format
    let mingw_gcc = "C:\\msys64\\mingw64\\bin\\gcc.exe";
    let runtime_obj_path = format!("{}_runtime.obj", output_path);
    let mut runtime_compile_cmd = Command::new(mingw_gcc);
    runtime_compile_cmd.arg("-c")
        .arg(runtime_c_path)
        .arg("-o").arg(&runtime_obj_path)
        .arg("-fno-stack-protector")
        .arg("-D_FORTIFY_SOURCE=0");
         
    let output = runtime_compile_cmd.output()
        .map_err(|e| format!("Failed to run gcc for runtime: {}", e))?;
        
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("GCC runtime compilation failed: {}", stderr));
    }
    
    // Now link using MinGW gcc
    let full_out_path = current_dir.join(output_path);
    let out_path_str = full_out_path.to_string_lossy().to_string();
    let full_obj_path = current_dir.join(&obj_path);
    let obj_path_str = full_obj_path.to_string_lossy().to_string();
    let full_runtime_path = current_dir.join(&runtime_obj_path);
    let runtime_path_str = full_runtime_path.to_string_lossy().to_string();
    
    let mingw_path = "C:\\MinGW\\bin";
    let mut link_cmd = Command::new(format!("{}/gcc.exe", mingw_path));
    link_cmd.arg("-o").arg(&out_path_str)
        .arg(&obj_path_str)
        .arg(&runtime_path_str)
        .arg("-lmsvcrt")
        .arg("-lkernel32")
        .arg("-luser32")
        .arg("-lshell32");
    
    let output = link_cmd.output()
        .map_err(|e| format!("Failed to run linker: {}", e))?;
    
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Linker failed: {}", stderr));
    }
    
    // Clean up temp files
    let _ = std::fs::remove_file(&ir_path);
    if optimize {
        let _ = std::fs::remove_file(&final_ir_path);
    }
    let _ = std::fs::remove_file(&obj_path);
    let _ = std::fs::remove_file(&runtime_obj_path);
    
    Ok(())
}

/// Compile module to object file only
pub fn compile_to_obj(module: &QamarModule, output_path: &str, optimize: bool) -> Result<(), String> {
    let ir_content = module.to_string();
    let ir_path = format!("{}.ll", output_path);
    
    std::fs::write(&ir_path, &ir_content)
        .map_err(|e| format!("Failed to write IR file: {}", e))?;
    
    let llvm_path = find_llvm_path()?;
    
    let mut final_ir_path = ir_path.clone();
    
    if optimize {
        let opt_ir_path = format!("{}_opt.ll", output_path);
        let mut opt_cmd = Command::new(format!("{}/opt.exe", llvm_path));
        opt_cmd.arg("-O3")
            .arg("-S") // output as text
            .arg(&ir_path)
            .arg("-o").arg(&opt_ir_path);
            
        let output = opt_cmd.output()
            .map_err(|e| format!("Failed to run opt: {}", e))?;
            
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Opt failed: {}", stderr));
        }
        
        final_ir_path = opt_ir_path;
    }
    
    // Use clang to compile IR to object
    let mut compile_cmd = Command::new(format!("{}/clang.exe", llvm_path));
    compile_cmd.arg("-c")
        .arg(&final_ir_path)
        .arg("-o").arg(output_path)
        .arg("--target=x86_64-pc-windows-msvc");
        
    if optimize {
        compile_cmd.arg("-O3");
    }
    
    let output = compile_cmd.output()
        .map_err(|e| format!("Failed to run clang: {}", e))?;
    
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Clang failed: {}", stderr));
    }
    
    let _ = std::fs::remove_file(&ir_path);
    if optimize {
        let _ = std::fs::remove_file(&final_ir_path);
    }
    
    Ok(())
}

/// Find the LLVM installation path
fn find_llvm_path() -> Result<String, String> {
    // First try environment variable (try 180 first, then 170)
    // Only use if it points to a valid path
    if let Ok(path) = std::env::var("LLVM_SYS_180_PREFIX") {
        let bin_path = format!("{}/bin", path);
        if std::path::Path::new(&bin_path).exists() {
            println!("Using LLVM from LLVM_SYS_180_PREFIX: {}", bin_path);
            return Ok(bin_path);
        }
    }
    if let Ok(path) = std::env::var("LLVM_SYS_170_PREFIX") {
        let bin_path = format!("{}/bin", path);
        if std::path::Path::new(&bin_path).exists() {
            return Ok(bin_path);
        }
    }
    
    // Try the bundled LLVM at a:\wtd\wtd\...
    let bundled = "a:\\wtd\\wtd\\clang+llvm-18.1.0-x86_64-pc-windows-msvc\\clang+llvm-18.1.0-x86_64-pc-windows-msvc\\bin";
    if std::path::Path::new(bundled).exists() {
        println!("Using bundled LLVM: {}", bundled);
        return Ok(bundled.to_string());
    }
    
    // Try to find via llvm-config (only if in PATH)
    let output = Command::new("llvm-config.exe")
        .arg("--bindir")
        .output();
    
    if let Ok(output) = output {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if std::path::Path::new(&path).exists() {
                return Ok(path);
            }
        }
    }
    
    Err("Could not find LLVM installation".to_string())
}

/// Find the w64devkit installation path
fn find_w64devkit_path() -> Result<String, String> {
    // Try environment variable first
    if let Ok(path) = std::env::var("W64DEVKIT_PATH") {
        return Ok(path);
    }
    
    // Try default path
    let default_path = "a:\\wtd\\wtd\\w64devkit-x64-2.5.0.7z\\w64devkit";
    if std::path::Path::new(default_path).exists() {
        return Ok(default_path.to_string());
    }
    
    // Try alternative default path
    let alt_path = "a:\\wtd\\wtd\\w64devkit-x64-2.5.0.7z\\w64devkit\\bin";
    if std::path::Path::new(&alt_path).exists() {
        return Ok(alt_path.to_string());
    }
    
    Err("Could not find w64devkit installation".to_string())
}

/// Run the executable and return the output
pub fn run_exe(exe_path: &str) -> Result<String, String> {
    let output = Command::new(exe_path)
        .output()
        .map_err(|e| format!("Failed to run executable: {}", e))?;
    
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    }
}

/// Compile an IR string directly to an executable file using w64devkit
pub fn compile_ir_to_exe(ir_code: &str, output_path: &str, optimize: bool) -> Result<(), String> {
    // Write IR to a temp file
    let ir_path = format!("{}.ll", output_path);
    std::fs::write(&ir_path, ir_code)
        .map_err(|e| format!("Failed to write IR file: {}", e))?;
    
    // Find LLVM installation path (for clang, opt, lld-link)
    let llvm_path = find_llvm_path()?;
    
    // Find w64devkit installation path (for gcc)
    let w64devkit_path = find_w64devkit_path()?;
    let w64devkit_bin = format!("{}/bin", w64devkit_path);
    
    println!("Using w64devkit at: {}", w64devkit_path);
    
    // Use full paths for all commands to avoid PATH issues (use backslashes)
    let w64devkit_gcc = format!("{}\\bin\\gcc.exe", w64devkit_path);
    let llvm_clang = format!("{}\\clang.exe", llvm_path);
    let llvm_opt = format!("{}\\opt.exe", llvm_path);
    
    // Set up environment with w64devkit bin and llvm bin in PATH for as.exe
    let mut env = std::env::vars().collect::<Vec<_>>();
    let current_path = env.iter().find(|(k, _)| k == "PATH")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    // Add both w64devkit bin and llvm bin to PATH (use semicolon separator)
    let new_path = format!("{};{};{}", w64devkit_bin, llvm_path, current_path);
    env.retain(|(k, _)| k != "PATH");
    env.push(("PATH".to_string(), new_path));
    
    // Compile runtime.c to object file using w64devkit's gcc
    let runtime_c_path = "a:\\wtd\\wtd\\src\\qamar\\runtime.c";
    let runtime_obj_path = format!("{}_runtime.o", output_path);
    
    let mut runtime_compile_cmd = Command::new(&w64devkit_gcc);
    runtime_compile_cmd.arg("-c")
        .arg(runtime_c_path)
        .arg("-o").arg(&runtime_obj_path)
        .arg("-fno-stack-protector")
        .arg("-D_FORTIFY_SOURCE=0")
        .arg("-fPIC")
        .arg("-O2")
        .envs(env.clone());
    
    println!("Compiling runtime with: {}", w64devkit_gcc);
    let output = runtime_compile_cmd.output()
        .map_err(|e| format!("Failed to run w64devkit gcc for runtime: {}", e))?;
        
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("w64devkit GCC runtime compilation failed: {}", stderr));
    }

    let mut final_ir_path = ir_path.clone();
    
    // Optimize IR if requested
    if optimize {
        let opt_ir_path = format!("{}_opt.ll", output_path);
        let mut opt_cmd = Command::new(&llvm_opt);
        opt_cmd.arg("-O3")
            .arg("-S") // output as text
            .arg(&ir_path)
            .arg("-o").arg(&opt_ir_path);
            
        let output = opt_cmd.output()
            .map_err(|e| format!("Failed to run opt: {}", e))?;
            
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Opt failed: {}", stderr));
        }
        
        final_ir_path = opt_ir_path;
    }
    
    // Compile to object file using clang (which can compile LLVM IR directly)
    let obj_path = format!("{}.o", output_path);
    let mut compile_cmd = Command::new(&llvm_clang);
    compile_cmd.arg("-c")
        .arg(&final_ir_path)
        .arg("-o").arg(&obj_path)
        .arg("--target=x86_64-pc-windows-msvc");
    
    if optimize {
        compile_cmd.arg("-O3");
    }
    
    // Use the same environment for clang (for as.exe)
    compile_cmd.envs(env.clone());
    
    println!("Compiling IR with: {}", llvm_clang);
    let output = compile_cmd.output()
        .map_err(|e| format!("Failed to run clang for IR: {}", e))?;
    
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Clang IR compilation failed: {}", stderr));
    }
    
    // Link using LLVM's lld-link.exe (better for LLVM IR) instead of w64devkit's gcc
    // w64devkit is still used for compiling runtime.c to object file
    let current_dir = std::env::current_dir()
        .map_err(|e| format!("Failed to get current dir: {}", e))?;
    let full_out_path = current_dir.join(output_path);
    let out_path_str = full_out_path.to_string_lossy().to_string();
    let full_obj_path = current_dir.join(&obj_path);
    let obj_path_str = full_obj_path.to_string_lossy().to_string();
    let full_runtime_path = current_dir.join(&runtime_obj_path);
    let runtime_path_str = full_runtime_path.to_string_lossy().to_string();
    
    // Use lld-link.exe from LLVM for linking (works better with clang-generated COFF objects)
    let lld_link = format!("{}\\lld-link.exe", llvm_path);
    
    let mut link_cmd = Command::new(&lld_link);
    link_cmd.arg("/OUT:".to_string() + &out_path_str)
        .arg(&obj_path_str)
        .arg(&runtime_path_str)
        .arg("/LIBPATH:".to_string() + &w64devkit_bin)
        .arg("/DEFAULTLIB:msvcrt.lib")
        .arg("/DEFAULTLIB:kernel32.lib")
        .arg("/DEFAULTLIB:user32.lib")
        .arg("/DEFAULTLIB:shell32.lib");
    
    println!("Linking with: {}", lld_link);
    let output = link_cmd.output()
        .map_err(|e| format!("Failed to run lld-link: {}", e))?;
    
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("lld-link failed: {}\nstdout: {}", stderr, stdout));
    }
    
    println!("Successfully linked using lld-link!");
    
    // Clean up temp files
    let _ = std::fs::remove_file(&ir_path);
    if optimize {
        let _ = std::fs::remove_file(&final_ir_path);
    }
    let _ = std::fs::remove_file(&obj_path);
    let _ = std::fs::remove_file(&runtime_obj_path);
    
    Ok(())
}

/// A simple example showing how to use Qamar
pub fn example_simple_add() -> String {
    // Create context and module
    let context = crate::qamar::QamarContext::new();
    let module = context.create_module("add_example");
    
    // Create function type: i32(i32, i32)
    let i32_type = context.i32_type();
    let func_type = context.function_type(&i32_type, &[&i32_type, &i32_type], false);
    
    // Add function to module
    let function = module.add_function("add", &func_type);
    
    // Create entry block
    let entry = function.append_basic_block("entry");
    
    // Create builder and position at entry
    let builder = crate::qamar::QamarBuilder::new(&context);
    builder.position_at_end(&entry);
    
    // Get parameters
    let params = function.get_params();
    let a = &params[0];
    let b = &params[1];
    
    // Generate: return a + b
    let result = builder.build_add(a, b, "result");
    builder.build_ret(&result);
    
    // Return IR
    module.to_string()
}

/// A more complex example with control flow
pub fn example_if_then() -> String {
    let context = crate::qamar::QamarContext::new();
    let module = context.create_module("if_example");
    
    let i32_type = context.i32_type();
    let _i1_type = context.i1_type();
    let func_type = context.function_type(&i32_type, &[&i32_type], false);
    
    let function = module.add_function("max", &func_type);
    let entry = function.append_basic_block("entry");
    let then_block = function.append_basic_block("then");
    let else_block = function.append_basic_block("else");
    let merge_block = function.append_basic_block("merge");
    
    let builder = crate::qamar::QamarBuilder::new(&context);
    builder.position_at_end(&entry);
    
    let params = function.get_params();
    let a = &params[0];
    
    // Create constant 10
    let ten = context.const_int(&i32_type, 10, false);
    
    // Compare: a > 10
    let cmp = builder.build_icmp(
        crate::qamar::ffi::LLVMIntSGT as i32,
        a,
        &ten,
        "cmp"
    );
    
    // Conditional branch
    builder.build_cond_br(&cmp, &then_block, &else_block);
    
    // Then block: return 100
    builder.position_at_end(&then_block);
    let then_result = context.const_int(&i32_type, 100, false);
    builder.build_br(&merge_block);
    
    // Else block: return a
    builder.position_at_end(&else_block);
    builder.build_br(&merge_block);
    
    // Merge block: phi node
    builder.position_at_end(&merge_block);
    let _phi = builder.build_phi(&i32_type, "result");
    
    // Add incoming values - simplif