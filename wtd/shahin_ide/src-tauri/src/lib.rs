use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[tauri::command]
fn read_file(path: String) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_file(path: String, content: String) -> Result<(), String> {
    fs::write(path, content).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_files(dir_path: String) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir_path).map_err(|e| e.to_string())?;
    
    for entry in entries {
        if let Ok(entry) = entry {
            if let Ok(file_name) = entry.file_name().into_string() {
                if file_name.ends_with(".wtd") || file_name.ends_with(".sha") {
                    files.push(file_name);
                }
            }
        }
    }
    Ok(files)
}

#[tauri::command]
fn run_shahin_code(file_path: String) -> Result<String, String> {
    // The compiler is in a:/wtd/wtd
    let compiler_dir = "a:/wtd/wtd";
    
    let output = Command::new("cargo")
        .arg("run")
        .arg("--")
        .arg(&file_path)
        .current_dir(compiler_dir)
        .output()
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if output.status.success() {
        if !stdout.is_empty() {
            Ok(stdout)
        } else {
            Ok(stderr)
        }
    } else {
        Err(format!("خطأ في الترجمة:\\n{}", stderr))
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            read_file,
            save_file,
            list_files,
            run_shahin_code
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
