// ═══════════════════════════════════════════════════════════════════════
// Shahin Package Manager
// Manages dependencies, packages, and project configuration
// ═══════════════════════════════════════════════════════════════════════

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

// ═══════════════════════════════════════════════════════════════════════
// Package Manifest (shahin.toml)
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManifest {
    pub package: PackageInfo,
    pub dependencies: Option<HashMap<String, String>>,
    pub dev_dependencies: Option<HashMap<String, String>>,
    pub shahin: Option<ShahinConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageInfo {
    pub name: String,
    pub version: String,
    pub authors: Option<Vec<String>>,
    pub description: Option<String>,
    pub license: Option<String>,
    pub repository: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShahinConfig {
    pub edition: Option<String>,
    pub binary: Option<BinaryConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinaryConfig {
    pub name: Option<String>,
    pub path: Option<String>,
}

impl PackageManifest {
    pub fn from_file(path: &Path) -> Result<Self, PackageError> {
        let content =
            fs::read_to_string(path).map_err(|e| PackageError::ReadError(path.to_path_buf(), e))?;

        let manifest: PackageManifest = toml::from_str(&content)
            .map_err(|e| PackageError::ParseError(path.to_path_buf(), e))?;

        Ok(manifest)
    }

    pub fn to_file(&self, path: &Path) -> Result<(), PackageError> {
        let content = toml::to_string_pretty(self).map_err(|e| PackageError::SerializeError(e))?;

        fs::write(path, content).map_err(|e| PackageError::WriteError(path.to_path_buf(), e))?;

        Ok(())
    }

    pub fn new(name: String, version: String) -> Self {
        Self {
            package: PackageInfo {
                name,
                version,
                authors: None,
                description: None,
                license: None,
                repository: None,
            },
            dependencies: Some(HashMap::new()),
            dev_dependencies: Some(HashMap::new()),
            shahin: Some(ShahinConfig {
                edition: Some("2021".to_string()),
                binary: None,
            }),
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Package Lock File (shahin.lock)
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageLock {
    pub version: String,
    pub packages: Vec<LockedPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    pub source: PackageSource,
    pub checksum: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum PackageSource {
    Registry { url: String },
    Git { url: String, rev: String },
    Local { path: String },
}

impl PackageLock {
    pub fn from_file(path: &Path) -> Result<Self, PackageError> {
        let content =
            fs::read_to_string(path).map_err(|e| PackageError::ReadError(path.to_path_buf(), e))?;

        let lock: PackageLock = toml::from_str(&content)
            .map_err(|e| PackageError::ParseError(path.to_path_buf(), e))?;

        Ok(lock)
    }

    pub fn to_file(&self, path: &Path) -> Result<(), PackageError> {
        let content = toml::to_string_pretty(self).map_err(|e| PackageError::SerializeError(e))?;

        fs::write(path, content).map_err(|e| PackageError::WriteError(path.to_path_buf(), e))?;

        Ok(())
    }

    pub fn new() -> Self {
        Self {
            version: "1".to_string(),
            packages: Vec::new(),
        }
    }
}

impl Default for PackageLock {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Package Registry
// ═══════════════════════════════════════════════════════════════════════

pub struct PackageRegistry {
    cache_dir: PathBuf,
    registry_url: String,
}

impl PackageRegistry {
    pub fn new(cache_dir: PathBuf, registry_url: String) -> Self {
        Self {
            cache_dir,
            registry_url,
        }
    }

    pub fn with_default_cache() -> Self {
        let cache_dir = dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".shahin")
            .join("registry");

        Self {
            cache_dir,
            registry_url: "https://registry.shahin-lang.org".to_string(),
        }
    }

    pub fn download_package(&self, name: &str, version: &str) -> Result<PathBuf, PackageError> {
        let package_dir = self.cache_dir.join(name).join(version);

        if package_dir.exists() {
            return Ok(package_dir);
        }

        fs::create_dir_all(&package_dir)
            .map_err(|e| PackageError::IoError(package_dir.clone(), e))?;

        // In a real implementation, this would download from the registry
        // For now, we just create the directory
        Ok(package_dir)
    }

    pub fn search(&self, _query: &str) -> Result<Vec<PackageInfo>, PackageError> {
        // In a real implementation, this would query the registry
        Ok(Vec::new())
    }

    pub fn publish(&self, _package_path: &Path) -> Result<(), PackageError> {
        // In a real implementation, this would upload to the registry
        Ok(())
    }
}

impl Default for PackageRegistry {
    fn default() -> Self {
        Self::with_default_cache()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Package Manager
// ═══════════════════════════════════════════════════════════════════════

pub struct PackageManager {
    project_dir: PathBuf,
    manifest: Option<PackageManifest>,
    lock: Option<PackageLock>,
    registry: PackageRegistry,
}

impl PackageManager {
    pub fn new(project_dir: PathBuf) -> Self {
        let registry = PackageRegistry::with_default_cache();

        Self {
            project_dir,
            manifest: None,
            lock: None,
            registry,
        }
    }

    pub fn load_manifest(&mut self) -> Result<(), PackageError> {
        let manifest_path = self.project_dir.join("shahin.toml");

        if !manifest_path.exists() {
            return Err(PackageError::ManifestNotFound(manifest_path));
        }

        self.manifest = Some(PackageManifest::from_file(&manifest_path)?);
        Ok(())
    }

    pub fn load_lock(&mut self) -> Result<(), PackageError> {
        let lock_path = self.project_dir.join("shahin.lock");

        if !lock_path.exists() {
            self.lock = Some(PackageLock::new());
            return Ok(());
        }

        self.lock = Some(PackageLock::from_file(&lock_path)?);
        Ok(())
    }

    pub const PROJECT_TEMPLATE: &'static str = "دالة رئيسية() -> عدد {\n    اطبع_نص(\"مرحبا من شاهين\")\n    رجع 0\n}\n";

    pub fn init(&self, name: String, version: String) -> Result<(), PackageError> {
        let manifest_path = self.project_dir.join("shahin.toml");
        if manifest_path.exists() {
            return Err(PackageError::ManifestExists(manifest_path));
        }

        // Create basic project structure before writing the manifest so a
        // failed directory/file creation never leaves a false-success manifest.
        let src_dir = self.project_dir.join("src");
        fs::create_dir_all(&src_dir).map_err(|e| PackageError::IoError(src_dir.clone(), e))?;

        let main_file = src_dir.join("main.sha");
        if !main_file.exists() {
            fs::write(&main_file, Self::PROJECT_TEMPLATE)
                .map_err(|e| PackageError::WriteError(main_file, e))?;
        }

        let manifest = PackageManifest::new(name, version);
        manifest.to_file(&manifest_path)?;

        Ok(())
    }

    pub fn add_dependency(&mut self, name: String, version: String) -> Result<(), PackageError> {
        if let Some(ref mut manifest) = self.manifest {
            if let Some(ref mut deps) = manifest.dependencies {
                deps.insert(name, version);
                self.save_manifest()?;
            }
        } else {
            return Err(PackageError::NoManifest);
        }

        Ok(())
    }

    pub fn remove_dependency(&mut self, name: &str) -> Result<(), PackageError> {
        if let Some(ref mut manifest) = self.manifest {
            if let Some(ref mut deps) = manifest.dependencies {
                deps.remove(name);
                self.save_manifest()?;
            }
        } else {
            return Err(PackageError::NoManifest);
        }

        Ok(())
    }

    pub fn install(&mut self) -> Result<(), PackageError> {
        self.load_manifest()?;
        self.load_lock()?;

        if let Some(ref manifest) = self.manifest {
            if let Some(ref deps) = manifest.dependencies {
                let mut entries = Vec::new();
                for (name, version) in deps {
                    let package_path = self.registry.download_package(name, version)?;
                    let checksum = self.calculate_checksum(&package_path)?;
                    entries.push((name.clone(), version.clone(), checksum));
                }

                let lock = self.lock.get_or_insert_with(PackageLock::new);
                for (name, version, checksum) in entries {
                    lock.packages.push(LockedPackage {
                        name,
                        version,
                        source: PackageSource::Registry {
                            url: self.registry.registry_url.clone(),
                        },
                        checksum,
                    });
                }

                self.save_lock()?;
            }
        }

        Ok(())
    }

    pub fn update(&mut self) -> Result<(), PackageError> {
        self.load_manifest()?;
        self.lock = Some(PackageLock::new());
        self.install()
    }

    pub fn build(&self) -> Result<(), PackageError> {
        // In a real implementation, this would compile the project
        Ok(())
    }

    pub fn clean(&self) -> Result<(), PackageError> {
        let target_dir = self.project_dir.join("target");
        if target_dir.exists() {
            fs::remove_dir_all(&target_dir).map_err(|e| PackageError::IoError(target_dir, e))?;
        }
        Ok(())
    }

    pub fn publish(&mut self) -> Result<(), PackageError> {
        self.load_manifest()?;

        let package_path = self.project_dir.clone();
        self.registry.publish(&package_path)
    }

    fn save_manifest(&self) -> Result<(), PackageError> {
        if let Some(ref manifest) = self.manifest {
            let manifest_path = self.project_dir.join("shahin.toml");
            manifest.to_file(&manifest_path)?;
        }
        Ok(())
    }

    fn save_lock(&self) -> Result<(), PackageError> {
        if let Some(ref lock) = self.lock {
            let lock_path = self.project_dir.join("shahin.lock");
            lock.to_file(&lock_path)?;
        }
        Ok(())
    }

    fn calculate_checksum(&self, _path: &Path) -> Result<String, PackageError> {
        // In a real implementation, this would calculate SHA256
        Ok("placeholder_checksum".to_string())
    }

    pub fn list_dependencies(&self) -> Result<Vec<(String, String)>, PackageError> {
        if let Some(ref manifest) = self.manifest {
            if let Some(ref deps) = manifest.dependencies {
                let mut result: Vec<_> = deps.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                result.sort();
                return Ok(result);
            }
        }
        Ok(Vec::new())
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Errors
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug)]
pub enum PackageError {
    ManifestNotFound(PathBuf),
    ManifestExists(PathBuf),
    NoManifest,
    ReadError(PathBuf, std::io::Error),
    WriteError(PathBuf, std::io::Error),
    ParseError(PathBuf, toml::de::Error),
    SerializeError(toml::ser::Error),
    IoError(PathBuf, std::io::Error),
    DownloadError(String),
    PublishError(String),
}

impl std::fmt::Display for PackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackageError::ManifestNotFound(path) => {
                write!(f, "Manifest not found: {}", path.display())
            }
            PackageError::ManifestExists(path) => {
                write!(f, "Manifest already exists: {}", path.display())
            }
            PackageError::NoManifest => {
                write!(f, "No manifest loaded")
            }
            PackageError::ReadError(path, e) => {
                write!(f, "Failed to read {}: {}", path.display(), e)
            }
            PackageError::WriteError(path, e) => {
                write!(f, "Failed to write {}: {}", path.display(), e)
            }
            PackageError::ParseError(path, e) => {
                write!(f, "Failed to parse {}: {}", path.display(), e)
            }
            PackageError::SerializeError(e) => {
                write!(f, "Failed to serialize: {}", e)
            }
            PackageError::IoError(path, e) => {
                write!(f, "IO error on {}: {}", path.display(), e)
            }
            PackageError::DownloadError(msg) => {
                write!(f, "Download error: {}", msg)
            }
            PackageError::PublishError(msg) => {
                write!(f, "Publish error: {}", msg)
            }
        }
    }
}

impl std::error::Error for PackageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PackageError::ReadError(_, e) => Some(e),
            PackageError::WriteError(_, e) => Some(e),
            PackageError::ParseError(_, e) => Some(e),
            PackageError::SerializeError(e) => Some(e),
            PackageError::IoError(_, e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_package_manifest_new() {
        let manifest = PackageManifest::new("test".to_string(), "0.1.0".to_string());
        assert_eq!(manifest.package.name, "test");
        assert_eq!(manifest.package.version, "0.1.0");
    }

    #[test]
    fn test_package_lock_new() {
        let lock = PackageLock::new();
        assert_eq!(lock.version, "1");
        assert!(lock.packages.is_empty());
    }

    #[test]
    fn test_package_manager_new() {
        let pm = PackageManager::new(PathBuf::from("."));
        assert_eq!(pm.project_dir, PathBuf::from("."));
    }

    #[test]
    fn test_add_dependency() {
        // Use an isolated directory: `add_dependency` saves shahin.toml, and
        // writing to the crate root dirties the tracked manifest in a clean
        // checkout (line-ending mismatch under core.autocrlf=true).
        let dir = tempfile::tempdir().expect("tempdir");
        let mut pm = PackageManager::new(dir.path().to_path_buf());
        pm.manifest = Some(PackageManifest::new(
            "test".to_string(),
            "0.1.0".to_string(),
        ));

        pm.add_dependency("dep1".to_string(), "1.0.0".to_string())
            .unwrap();

        let deps = pm.list_dependencies().unwrap();
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].0, "dep1");
        assert!(dir.path().join("shahin.toml").exists());
    }
}
