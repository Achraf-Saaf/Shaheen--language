use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CompilerFingerprint {
    pub compiler_version: String,
    pub git_commit: String,
    pub llvm_version: String,
    pub target_triple: String,
    pub optimization: String,
    pub hash_algorithm: String,
    pub specification_version: String,
    pub grammar_version: String,
    pub build_time: String,
}

fn run_cmd(cmd: &str, args: &[&str]) -> Option<String> {
    std::process::Command::new(cmd)
        .args(args)
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                String::from_utf8(o.stdout)
                    .ok()
                    .map(|s| s.trim().to_string())
            } else {
                None
            }
        })
}

fn get_git_commit() -> String {
    run_cmd("git", &["rev-parse", "HEAD"]).unwrap_or_else(|| "unknown".to_string())
}

fn get_target_triple() -> String {
    std::env::consts::ARCH.to_string() + "-" + std::env::consts::OS.to_string().as_str()
}

fn get_llvm_version() -> String {
    run_cmd("llc", &["--version"])
        .and_then(|v| v.lines().next().map(|l| l.to_string()))
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn collect_fingerprint() -> CompilerFingerprint {
    CompilerFingerprint {
        compiler_version: env!("CARGO_PKG_VERSION").to_string(),
        git_commit: get_git_commit(),
        llvm_version: get_llvm_version(),
        target_triple: get_target_triple(),
        optimization: "debug".to_string(),
        hash_algorithm: "MD5".to_string(),
        specification_version: "1.0".to_string(),
        grammar_version: "1.0".to_string(),
        build_time: chrono_now().unwrap_or_else(|| "unknown".to_string()),
    }
}

fn chrono_now() -> Option<String> {
    let output = std::process::Command::new("powershell")
        .args(["-Command", "Get-Date -Format 'yyyy-MM-ddTHH:mm:ssZ'"])
        .output()
        .ok()?;
    if output.status.success() {
        String::from_utf8(output.stdout)
            .ok()
            .map(|s| s.trim().to_string())
    } else {
        None
    }
}

impl CompilerFingerprint {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn to_map(&self) -> HashMap<String, String> {
        let mut m = HashMap::new();
        m.insert("compiler_version".into(), self.compiler_version.clone());
        m.insert("git_commit".into(), self.git_commit.clone());
        m.insert("llvm_version".into(), self.llvm_version.clone());
        m.insert("target_triple".into(), self.target_triple.clone());
        m.insert("optimization".into(), self.optimization.clone());
        m.insert("hash_algorithm".into(), self.hash_algorithm.clone());
        m.insert(
            "specification_version".into(),
            self.specification_version.clone(),
        );
        m.insert("grammar_version".into(), self.grammar_version.clone());
        m.insert("build_time".into(), self.build_time.clone());
        m
    }
}
