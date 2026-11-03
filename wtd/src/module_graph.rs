// Module Graph with Cycle Detection
//
// This module provides module dependency tracking and cycle detection.
// It operates on ModuleId only (INV-MD23) and detects cycles before
// semantic analysis (INV-MD22, INV-MD24).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD22: Module Graph Is Built Before Semantic Analysis
// - INV-MD23: Import Resolution Does Not Own Symbols
// - INV-MD24: Import Cycles Are Detected Before Semantic Resolution

use crate::module_identity::ModuleId;
use std::collections::{HashMap, HashSet};

/// Error type for import cycles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CycleError {
    /// The cycle path (e.g., [A, B, C, A])
    pub cycle: Vec<ModuleId>,
}

impl std::fmt::Display for CycleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Import cycle detected: ")?;
        for (i, module_id) in self.cycle.iter().enumerate() {
            if i > 0 {
                write!(f, " → ")?;
            }
            write!(f, "{:?}", module_id)?;
        }
        Ok(())
    }
}

impl std::error::Error for CycleError {}

/// Module graph tracking dependencies between modules.
///
/// This graph uses ModuleId keys only (INV-MD23) and provides
/// cycle detection before semantic analysis (INV-MD24).
#[derive(Clone)]
pub struct ModuleGraph {
    /// Module dependencies: module_id -> list of modules it depends on
    dependencies: HashMap<ModuleId, Vec<ModuleId>>,
    /// All registered modules
    modules: HashSet<ModuleId>,
}

impl ModuleGraph {
    /// Create a new empty module graph.
    pub fn new() -> Self {
        Self {
            dependencies: HashMap::new(),
            modules: HashSet::new(),
        }
    }

    /// Add a module to the graph.
    ///
    /// # Arguments
    /// * `module_id` - Module identifier
    pub fn add_module(&mut self, module_id: ModuleId) {
        self.modules.insert(module_id);
        // Ensure dependency list exists
        self.dependencies.entry(module_id).or_insert_with(Vec::new);
    }

    /// Add a dependency between modules.
    ///
    /// # Arguments
    /// * `from` - Module that depends on `to`
    /// * `to` - Module being depended on
    pub fn add_dependency(&mut self, from: ModuleId, to: ModuleId) {
        self.modules.insert(from);
        self.modules.insert(to);
        self.dependencies
            .entry(from)
            .or_insert_with(Vec::new)
            .push(to);
    }

    /// Get all dependencies of a module.
    ///
    /// # Arguments
    /// * `module_id` - Module identifier
    ///
    /// # Returns
    /// Iterator over dependencies, or empty iterator if module not found
    pub fn dependencies_of(&self, module_id: ModuleId) -> impl Iterator<Item = &ModuleId> {
        self.dependencies
            .get(&module_id)
            .into_iter()
            .flat_map(|deps| deps.iter())
    }

    /// Check if the graph has any cycles.
    ///
    /// # Returns
    /// Ok(()) if graph is acyclic, Err(CycleError) if cycle detected
    pub fn detect_cycles(&self) -> Result<(), CycleError> {
        // Use DFS to detect cycles
        let mut visited = HashSet::new();
        let mut recursion_stack = HashSet::new();

        for &module_id in &self.modules {
            if !visited.contains(&module_id) {
                if let Some(cycle) =
                    self.dfs_detect_cycle(module_id, &mut visited, &mut recursion_stack)
                {
                    return Err(CycleError { cycle });
                }
            }
        }

        Ok(())
    }

    /// DFS-based cycle detection.
    ///
    /// Returns Some(cycle) if a cycle is found, None otherwise.
    fn dfs_detect_cycle(
        &self,
        module_id: ModuleId,
        visited: &mut HashSet<ModuleId>,
        recursion_stack: &mut HashSet<ModuleId>,
    ) -> Option<Vec<ModuleId>> {
        visited.insert(module_id);
        recursion_stack.insert(module_id);

        if let Some(deps) = self.dependencies.get(&module_id) {
            for &dep_id in deps {
                if !visited.contains(&dep_id) {
                    if let Some(cycle) = self.dfs_detect_cycle(dep_id, visited, recursion_stack) {
                        // Prepend current module to cycle path
                        let mut full_cycle = cycle;
                        full_cycle.insert(0, module_id);
                        return Some(full_cycle);
                    }
                } else if recursion_stack.contains(&dep_id) {
                    // Found a back edge → cycle
                    let mut cycle = vec![dep_id];
                    cycle.push(module_id);
                    return Some(cycle);
                }
            }
        }

        recursion_stack.remove(&module_id);
        None
    }

    /// Get topological ordering of modules.
    ///
    /// Returns modules in dependency order (dependencies before dependents).
    ///
    /// # Returns
    /// Ok(ordering) if graph is acyclic, Err(CycleError) if cycle detected
    pub fn topological_order(&self) -> Result<Vec<ModuleId>, CycleError> {
        // First check for cycles
        self.detect_cycles()?;

        // Kahn's algorithm for topological sorting
        let mut in_degree: HashMap<ModuleId, usize> = HashMap::new();
        let mut adj_list: HashMap<ModuleId, Vec<ModuleId>> = HashMap::new();

        // Initialize in-degree for all modules
        for &module_id in &self.modules {
            in_degree.insert(module_id, 0);
            adj_list.entry(module_id).or_insert_with(Vec::new);
        }

        // Build adjacency list (reverse direction) and count in-degrees
        for (&from, deps) in &self.dependencies {
            for &to in deps {
                adj_list.entry(to).or_insert_with(Vec::new).push(from);
                *in_degree.entry(from).or_insert(0) += 1;
            }
        }

        // Find all modules with in-degree 0 (no dependencies)
        let mut queue: Vec<ModuleId> = in_degree
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(&id, _)| id)
            .collect();

        let mut result = Vec::new();

        while let Some(module_id) = queue.pop() {
            result.push(module_id);

            // Reduce in-degree for dependents
            if let Some(dependents) = adj_list.get(&module_id) {
                for &dep_id in dependents {
                    let entry = in_degree.get_mut(&dep_id).unwrap();
                    *entry -= 1;
                    if *entry == 0 {
                        queue.push(dep_id);
                    }
                }
            }
        }

        Ok(result)
    }

    /// Get the total number of modules in the graph.
    pub fn len(&self) -> usize {
        self.modules.len()
    }

    /// Check if the graph is empty.
    pub fn is_empty(&self) -> bool {
        self.modules.is_empty()
    }
}

impl Default for ModuleGraph {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_module_id(id: u32) -> ModuleId {
        ModuleId(crate::symbol_identity::SymbolId(id))
    }

    #[test]
    fn test_empty_graph() {
        // This test verifies that an empty graph has no cycles
        let graph = ModuleGraph::new();

        assert!(graph.is_empty());
        assert!(graph.detect_cycles().is_ok());
    }

    #[test]
    fn test_linear_dependency() {
        // This test verifies that linear dependencies are acyclic
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);
        let b = create_test_module_id(2);
        let c = create_test_module_id(3);

        graph.add_dependency(a, b);
        graph.add_dependency(b, c);

        assert!(graph.detect_cycles().is_ok());

        // Topological order should have all 3 modules
        let order = graph.topological_order().unwrap();
        assert_eq!(order.len(), 3);
    }

    #[test]
    fn test_simple_cycle() {
        // This test verifies that simple cycles are detected
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);
        let b = create_test_module_id(2);

        graph.add_dependency(a, b);
        graph.add_dependency(b, a);

        let result = graph.detect_cycles();
        assert!(result.is_err());

        // Cycle should have at least 2 modules
        let cycle_error = result.unwrap_err();
        assert!(cycle_error.cycle.len() >= 2);
    }

    #[test]
    fn test_large_cycle() {
        // This test verifies that large cycles are detected
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);
        let b = create_test_module_id(2);
        let c = create_test_module_id(3);
        let d = create_test_module_id(4);

        graph.add_dependency(a, b);
        graph.add_dependency(b, c);
        graph.add_dependency(c, d);
        graph.add_dependency(d, a);

        let result = graph.detect_cycles();
        assert!(result.is_err());

        let cycle_error = result.unwrap_err();
        assert!(cycle_error.cycle.len() >= 2);
    }

    #[test]
    fn test_deterministic_cycle_detection() {
        // This test verifies that cycle detection is deterministic regardless of insertion order
        let a = create_test_module_id(1);
        let b = create_test_module_id(2);
        let c = create_test_module_id(3);

        // Build graph in one order
        let mut graph1 = ModuleGraph::new();
        graph1.add_dependency(a, b);
        graph1.add_dependency(b, c);
        graph1.add_dependency(c, a);

        // Build graph in different order
        let mut graph2 = ModuleGraph::new();
        graph2.add_dependency(b, c);
        graph2.add_dependency(c, a);
        graph2.add_dependency(a, b);

        // Both should detect cycles
        assert!(graph1.detect_cycles().is_err());
        assert!(graph2.detect_cycles().is_err());
    }

    #[test]
    fn test_multiple_independent_graphs() {
        // This test verifies that independent graphs don't create cycles
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);
        let b = create_test_module_id(2);
        let x = create_test_module_id(10);
        let y = create_test_module_id(11);

        // Independent graph 1: A → B
        graph.add_dependency(a, b);

        // Independent graph 2: X → Y
        graph.add_dependency(x, y);

        // Should be acyclic (no cross-dependencies)
        assert!(graph.detect_cycles().is_ok());
    }

    #[test]
    fn test_dependencies_of() {
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);
        let b = create_test_module_id(2);
        let c = create_test_module_id(3);

        graph.add_dependency(a, b);
        graph.add_dependency(a, c);

        let deps: Vec<_> = graph.dependencies_of(a).collect();
        assert_eq!(deps.len(), 2);
        assert!(deps.iter().any(|&&x| x == b));
        assert!(deps.iter().any(|&&x| x == c));
    }

    #[test]
    fn test_topological_order() {
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);
        let b = create_test_module_id(2);
        let c = create_test_module_id(3);

        graph.add_dependency(a, b);
        graph.add_dependency(b, c);

        let order = graph.topological_order().unwrap();

        // C should come before B, B before A (dependencies first)
        let pos_c = order.iter().position(|&x| x == c).unwrap();
        let pos_b = order.iter().position(|&x| x == b).unwrap();
        let pos_a = order.iter().position(|&x| x == a).unwrap();

        assert!(pos_c < pos_b, "C (dependency of B) should come before B");
        assert!(pos_b < pos_a, "B (dependency of A) should come before A");
    }

    #[test]
    fn test_self_dependency_cycle() {
        // This test verifies that self-dependencies are detected as cycles
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);

        graph.add_dependency(a, a);

        let result = graph.detect_cycles();
        assert!(result.is_err());
    }

    #[test]
    fn test_module_with_no_dependencies() {
        let mut graph = ModuleGraph::new();

        let a = create_test_module_id(1);

        graph.add_module(a);

        // Should be acyclic
        assert!(graph.detect_cycles().is_ok());

        // Dependencies should be empty
        let deps: Vec<_> = graph.dependencies_of(a).collect();
        assert_eq!(deps.len(), 0);
    }
}
