//! Call Graph module for effect system integration.
//!
//! Tracks function call relationships for effect inference.

use std::collections::HashMap;

/// Call graph node
#[derive(Debug, Clone)]
pub struct CallGraphNode {
    /// Function name (for now using String)
    pub name: String,
    /// Functions this function calls
    pub callees: Vec<String>,
    /// Functions that call this function
    pub callers: Vec<String>,
}

/// Call graph for a module
#[derive(Debug, Clone, Default)]
pub struct CallGraph {
    /// Map from function name to its node
    nodes: HashMap<String, CallGraphNode>,
}

impl CallGraph {
    /// Create a new call graph
    pub fn new() -> Self {
        CallGraph {
            nodes: HashMap::new(),
        }
    }
    
    /// Add a function to the graph
    pub fn add_function(&mut self, name: &str) {
        if !self.nodes.contains_key(name) {
            self.nodes.insert(name.to_string(), CallGraphNode {
                name: name.to_string(),
                callees: Vec::new(),
                callers: Vec::new(),
            });
        }
    }
    
    /// Add a call edge
    pub fn add_call(&mut self, caller: &str, callee: &str) {
        self.add_function(caller);
        self.add_function(callee);
        
        if let Some(node) = self.nodes.get_mut(caller) {
            if !node.callees.contains(&callee.to_string()) {
                node.callees.push(callee.to_string());
            }
        }
        if let Some(node) = self.nodes.get_mut(callee) {
            if !node.callers.contains(&caller.to_string()) {
                node.callers.push(caller.to_string());
            }
        }
    }
    
    /// Get a function node
    pub fn get(&self, name: &str) -> Option<&CallGraphNode> {
        self.nodes.get(name)
    }
    
    /// Get a function node (mutable)
    pub fn get_mut(&mut self, name: &str) -> Option<&mut CallGraphNode> {
        self.nodes.get_mut(name)
    }
    
    /// Get callees of a function
    pub fn get_callees(&self, name: &str) -> Option<&Vec<String>> {
        self.nodes.get(name).map(|n| &n.callees)
    }
    
    /// Get callers of a function
    pub fn get_callers(&self, name: &str) -> Option<&Vec<String>> {
        self.nodes.get(name).map(|n| &n.callers)
    }
    
    /// Check if function exists
    pub fn contains(&self, name: &str) -> bool {
        self.nodes.contains_key(name)
    }
    
    /// Get function node by name
    pub fn get_function(&self, name: &str) -> Option<&CallGraphNode> {
        self.nodes.get(name)
    }
    
    /// Iterate all functions
    pub fn iter(&self) -> impl Iterator<Item = &CallGraphNode> {
        self.nodes.values()
    }
    
    /// Number of functions
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_call_graph_basic() {
        let mut graph = CallGraph::new();
        graph.add_function("main");
        graph.add_function("foo");
        graph.add_call("main", "foo");
        
        assert_eq!(graph.len(), 2);
        assert!(graph.contains("main"));
        assert!(graph.contains("foo"));
        
        let main_node = graph.get("main").unwrap();
        assert_eq!(main_node.callees, vec!["foo"]);
        assert_eq!(main_node.callers, Vec::<String>::new());
        
        let foo_node = graph.get("foo").unwrap();
        assert_eq!(foo_node.callers, vec!["main"]);
    }
}