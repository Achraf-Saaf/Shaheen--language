// ═══════════════════════════════════════════════════════════════════════
// Shahin Incremental Compilation
// Compiles only changed files based on dependency graph
// ═══════════════════════════════════════════════════════════════════════

use digest::Digest;
use md5::Md5;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

// ═══════════════════════════════════════════════════════════════════════
// File Hash
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct FileHash {
    pub path: PathBuf,
    pub hash: String,
    pub modified_time: u64,
}

impl FileHash {
    pub fn new(path: PathBuf, hash: String, modified_time: u64) -> Self {
        Self {
            path,
            hash,
            modified_time,
        }
    }

    pub fn compute(path: &Path) -> Result<Self, std::io::Error> {
        let content = fs::read_to_string(path)?;
        let hash = format!("{:x}", Md5::digest(content.as_bytes()));
        let metadata = fs::metadata(path)?;
        let modified_time = metadata
            .modified()
            .unwrap_or(SystemTime::UNIX_EPOCH)
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Ok(Self::new(path.to_path_buf(), hash, modified_time))
    }

    pub fn is_changed(&self, other: &FileHash) -> bool {
        self.hash != other.hash || self.modified_time != other.modified_time
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Dependency Graph
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyGraph {
    pub nodes: HashMap<PathBuf, DependencyNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyNode {
    pub file_hash: FileHash,
    pub dependencies: HashSet<PathBuf>,
    pub dependents: HashSet<PathBuf>,
}

impl DependencyGraph {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
        }
    }

    pub fn add_node(&mut self, file_hash: FileHash) {
        let path = file_hash.path.clone();
        self.nodes.insert(
            path.clone(),
            DependencyNode {
                file_hash,
                dependencies: HashSet::new(),
                dependents: HashSet::new(),
            },
        );
    }

    pub fn add_dependency(&mut self, from: &Path, to: &Path) {
        if let Some(node) = self.nodes.get_mut(from) {
            node.dependencies.insert(to.to_path_buf());
        }

        if let Some(node) = self.nodes.get_mut(to) {
            node.dependents.insert(from.to_path_buf());
        }
    }

    pub fn remove_dependency(&mut self, from: &Path, to: &Path) {
        if let Some(node) = self.nodes.get_mut(from) {
            node.dependencies.remove(to);
        }

        if let Some(node) = self.nodes.get_mut(to) {
            node.dependents.remove(from);
        }
    }

    pub fn get_dependents(&self, file: &Path) -> HashSet<PathBuf> {
        self.nodes
            .get(file)
            .map(|node| node.dependents.clone())
            .unwrap_or_default()
    }

    pub fn get_dependencies(&self, file: &Path) -> HashSet<PathBuf> {
        self.nodes
            .get(file)
            .map(|node| node.dependencies.clone())
            .unwrap_or_default()
    }

    pub fn get_transitive_dependents(&self, file: &Path) -> HashSet<PathBuf> {
        let mut dependents = HashSet::new();
        let mut queue = vec![file.to_path_buf()];

        while let Some(current) = queue.pop() {
            if let Some(node) = self.nodes.get(&current) {
                for dependent in &node.dependents {
                    if dependents.insert(dependent.clone()) {
                        queue.push(dependent.clone());
                    }
                }
            }
        }

        dependents
    }

    pub fn get_transitive_dependencies(&self, file: &Path) -> HashSet<PathBuf> {
        let mut dependencies = HashSet::new();
        let mut queue = vec![file.to_path_buf()];

        while let Some(current) = queue.pop() {
            if let Some(node) = self.nodes.get(&current) {
                for dependency in &node.dependencies {
                    if dependencies.insert(dependency.clone()) {
                        queue.push(dependency.clone());
                    }
                }
            }
        }

        dependencies
    }

    pub fn remove_node(&mut self, file: &Path) {
        if let Some(node) = self.nodes.remove(file) {
            // Remove from dependencies of dependents
            for dependent in node.dependents {
                if let Some(dep_node) = self.nodes.get_mut(&dependent) {
                    dep_node.dependencies.remove(file);
                }
            }

            // Remove from dependents of dependencies
            for dependency in node.dependencies {
                if let Some(dep_node) = self.nodes.get_mut(&dependency) {
                    dep_node.dependents.remove(file);
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }
}

impl Default for DependencyGraph {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Compilation Cache
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilationCache {
    pub dependency_graph: DependencyGraph,
    pub compiled_artifacts: HashMap<PathBuf, CompiledArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledArtifact {
    pub output_path: PathBuf,
    pub hash: String,
    pub compilation_time: u64,
}

impl CompilationCache {
    pub fn new() -> Self {
        Self {
            dependency_graph: DependencyGraph::new(),
            compiled_artifacts: HashMap::new(),
        }
    }

    pub fn load(path: &Path) -> Result<Self, std::io::Error> {
        let content = fs::read_to_string(path)?;
        let cache: CompilationCache = serde_json::from_str(&content)?;
        Ok(cache)
    }

    pub fn save(&self, path: &Path) -> Result<(), std::io::Error> {
        let content = serde_json::to_string_pretty(self)?;
        fs::write(path, content)?;
        Ok(())
    }

    pub fn invalidate(&mut self, file: &Path) {
        // Remove file from dependency graph
        self.dependency_graph.remove_node(file);

        // Remove compiled artifact
        self.compiled_artifacts.remove(file);
    }

    pub fn update_file(&mut self, file_hash: FileHash) {
        self.dependency_graph.add_node(file_hash);
    }

    pub fn add_compiled_artifact(&mut self, source: &Path, artifact: CompiledArtifact) {
        self.compiled_artifacts
            .insert(source.to_path_buf(), artifact);
    }

    pub fn get_compiled_artifact(&self, source: &Path) -> Option<&CompiledArtifact> {
        self.compiled_artifacts.get(source)
    }

    pub fn needs_recompilation(&self, file: &Path) -> bool {
        // Check if file exists in cache
        if !self.dependency_graph.nodes.contains_key(file) {
            return true;
        }

        // Check if file hash changed
        if let Ok(current_hash) = FileHash::compute(file) {
            if let Some(node) = self.dependency_graph.nodes.get(file) {
                if current_hash.is_changed(&node.file_hash) {
                    return true;
                }
            }
        }

        // Check if any dependency changed
        let dependencies = self.dependency_graph.get_transitive_dependencies(file);
        for dep in dependencies {
            if let Ok(current_hash) = FileHash::compute(&dep) {
                if let Some(node) = self.dependency_graph.nodes.get(&dep) {
                    if current_hash.is_changed(&node.file_hash) {
                        return true;
                    }
                }
            }
        }

        false
    }

    pub fn get_files_to_recompile(&self, changed_files: &[PathBuf]) -> Vec<PathBuf> {
        let mut files_to_recompile = HashSet::new();

        for file in changed_files {
            files_to_recompile.insert(file.clone());
            let dependents = self.dependency_graph.get_transitive_dependents(file);
            for dependent in dependents {
                files_to_recompile.insert(dependent);
            }
        }

        files_to_recompile.into_iter().collect()
    }
}

impl Default for CompilationCache {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Incremental Compiler
// ═══════════════════════════════════════════════════════════════════════

pub struct IncrementalCompiler {
    cache_dir: PathBuf,
    cache: CompilationCache,
}

impl IncrementalCompiler {
    pub fn new(project_dir: PathBuf) -> Self {
        let cache_dir = project_dir.join("target").join("cache");
        let cache_path = cache_dir.join("incremental_cache.json");

        let cache = if cache_path.exists() {
            CompilationCache::load(&cache_path).unwrap_or_default()
        } else {
            CompilationCache::new()
        };

        Self { cache_dir, cache }
    }

    pub fn analyze_dependencies(
        &mut self,
        _source: &Path,
    ) -> Result<HashSet<PathBuf>, std::io::Error> {
        // In a real implementation, this would parse the source and extract imports
        // For now, return empty
        Ok(HashSet::new())
    }

    pub fn update_cache(&mut self, source: &Path, dependencies: HashSet<PathBuf>) {
        let file_hash = FileHash::compute(source)
            .unwrap_or_else(|_| FileHash::new(source.to_path_buf(), "error".to_string(), 0));

        self.cache.update_file(file_hash);

        // Update dependencies
        for dep in &dependencies {
            self.cache.dependency_graph.add_dependency(source, dep);
        }
    }

    pub fn save_cache(&self) -> Result<(), std::io::Error> {
        fs::create_dir_all(&self.cache_dir)?;
        let cache_path = self.cache_dir.join("incremental_cache.json");
        self.cache.save(&cache_path)
    }

    pub fn get_files_to_compile(&self, all_files: &[PathBuf]) -> Vec<PathBuf> {
        let mut files_to_compile = Vec::new();

        for file in all_files {
            if self.cache.needs_recompilation(file) {
                files_to_compile.push(file.clone());
            }
        }

        files_to_compile
    }

    pub fn invalidate_file(&mut self, file: &Path) {
        self.cache.invalidate(file);
    }

    pub fn mark_compiled(&mut self, source: &Path, output: &Path) {
        let artifact = CompiledArtifact {
            output_path: output.to_path_buf(),
            hash: format!("{:x}", Md5::digest(output.to_string_lossy().as_bytes())),
            compilation_time: std::time::SystemTime::now()
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        };

        self.cache.add_compiled_artifact(source, artifact);
    }

    pub fn get_cache(&self) -> &CompilationCache {
        &self.cache
    }

    pub fn get_cache_mut(&mut self) -> &mut CompilationCache {
        &mut self.cache
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Dependency Visualizer
// ═══════════════════════════════════════════════════════════════════════

pub struct DependencyVisualizer;

impl DependencyVisualizer {
    pub fn to_dot(graph: &DependencyGraph) -> String {
        let mut dot = String::new();
        dot.push_str("digraph dependencies {\n");
        dot.push_str("    rankdir=LR;\n");
        dot.push_str("    node [shape=box];\n\n");

        for (path, node) in &graph.nodes {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            dot.push_str(&format!(
                "    \"{}\" [label=\"{}\"];\n",
                path.display(),
                name
            ));

            for dep in &node.dependencies {
                let _dep_name = dep.file_name().unwrap_or_default().to_string_lossy();
                dot.push_str(&format!(
                    "    \"{}\" -> \"{}\";\n",
                    path.display(),
                    dep.display()
                ));
            }
        }

        dot.push_str("}\n");
        dot
    }

    pub fn to_mermaid(graph: &DependencyGraph) -> String {
        let mut mermaid = String::new();
        mermaid.push_str("graph LR\n");

        for (path, node) in &graph.nodes {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            mermaid.push_str(&format!("    {}[\"{}\"]\n", name, name));

            for dep in &node.dependencies {
                let dep_name = dep.file_name().unwrap_or_default().to_string_lossy();
                mermaid.push_str(&format!("    {} --> {}\n", name, dep_name));
            }
        }

        mermaid
    }

    pub fn print_tree(graph: &DependencyGraph, root: &Path) -> String {
        let mut output = String::new();
        let mut visited = HashSet::new();
        Self::print_tree_recursive(graph, root, 0, &mut output, &mut visited);
        output
    }

    fn print_tree_recursive(
        graph: &DependencyGraph,
        file: &Path,
        depth: usize,
        output: &mut String,
        visited: &mut HashSet<PathBuf>,
    ) {
        if visited.contains(file) {
            output.push_str(&format!(
                "{}{} (circular)\n",
                "  ".repeat(depth),
                file.display()
            ));
            return;
        }

        visited.insert(file.to_path_buf());
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        output.push_str(&format!("{}{}\n", "  ".repeat(depth), name));

        if let Some(node) = graph.nodes.get(file) {
            for dep in &node.dependencies {
                Self::print_tree_recursive(graph, dep, depth + 1, output, visited);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_hash_compute() {
        let temp_file = PathBuf::from("test_temp.sha");
        fs::write(&temp_file, "test content").unwrap();
        let hash = FileHash::compute(&temp_file).unwrap();
        assert_eq!(hash.path, temp_file);
        fs::remove_file(&temp_file).unwrap();
    }

    #[test]
    fn test_dependency_graph() {
        let mut graph = DependencyGraph::new();
        let file1 = PathBuf::from("file1.sha");
        let file2 = PathBuf::from("file2.sha");

        let hash1 = FileHash::new(file1.clone(), "hash1".to_string(), 0);
        let hash2 = FileHash::new(file2.clone(), "hash2".to_string(), 0);

        graph.add_node(hash1);
        graph.add_node(hash2);
        graph.add_dependency(&file1, &file2);

        let deps = graph.get_dependencies(&file1);
        assert!(deps.contains(&file2));

        let dependents = graph.get_dependents(&file2);
        assert!(dependents.contains(&file1));
    }

    #[test]
    fn test_compilation_cache() {
        let cache = CompilationCache::new();
        assert!(cache.compiled_artifacts.is_empty());
        assert_eq!(cache.compiled_artifacts.len(), 0);
    }

    #[test]
    fn test_incremental_compiler() {
        let compiler = IncrementalCompiler::new(PathBuf::from("."));
        let expected = PathBuf::from(".").join("target").join("cache");
        assert_eq!(compiler.cache_dir, expected);
    }

    #[test]
    fn test_dependency_visualizer() {
        let mut graph = DependencyGraph::new();
        let file1 = PathBuf::from("file1.sha");
        let file2 = PathBuf::from("file2.sha");

        graph.add_node(FileHash::new(file1.clone(), "hash1".to_string(), 0));
        graph.add_node(FileHash::new(file2.clone(), "hash2".to_string(), 0));
        graph.add_dependency(&file1, &file2);

        let dot = DependencyVisualizer::to_dot(&graph);
        assert!(dot.contains("digraph dependencies"));
    }
}
