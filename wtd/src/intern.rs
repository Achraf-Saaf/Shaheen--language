//! InternPool — string interning for the Shahin compiler.
//!
//! All identifiers, keywords, and string literals in the AST
//! are represented as `SymbolId` (a `usize` index into InternPool),
//! never as `String`. This enables O(1) comparison, reduces memory,
//! and speeds up HashMap lookups.

use std::collections::HashMap;

/// An interned string ID — newtype over `usize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymbolId(pub usize);

/// A node ID in the AST arena — newtype over `usize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub usize);

/// A span ID in the span table — newtype over `usize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpanId(pub usize);

/// A file ID in the source file table — newtype over `usize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub usize);

/// A type ID in the type map — newtype over `usize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeId(pub usize);

/// String interning pool.
///
/// # Example
/// ```ignore
/// use shahin::intern::InternPool;
/// let mut pool = InternPool::new();
/// let id = pool.intern("عدد");
/// assert_eq!(pool.get(id), "عدد");
/// ```
pub struct InternPool {
    strings: Vec<String>,
    lookup: HashMap<String, SymbolId>,
}

impl InternPool {
    pub fn new() -> Self {
        InternPool {
            strings: Vec::new(),
            lookup: HashMap::new(),
        }
    }

    pub fn with_capacity(cap: usize) -> Self {
        InternPool {
            strings: Vec::with_capacity(cap),
            lookup: HashMap::with_capacity(cap),
        }
    }

    /// Intern a string. Returns the existing `SymbolId` if already interned.
    pub fn intern(&mut self, s: &str) -> SymbolId {
        if let Some(&id) = self.lookup.get(s) {
            return id;
        }
        let id = SymbolId(self.strings.len());
        self.strings.push(s.to_string());
        self.lookup.insert(s.to_string(), id);
        id
    }

    /// Retrieve a string by its `SymbolId`.
    pub fn get(&self, id: SymbolId) -> &str {
        &self.strings[id.0]
    }

    /// Look up a string and return its `SymbolId` if already interned.
    /// Read-only — does NOT create new entries.
    pub fn lookup(&self, s: &str) -> Option<SymbolId> {
        self.lookup.get(s).copied()
    }

    /// Number of unique strings interned.
    pub fn len(&self) -> usize {
        self.strings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }
}

impl Default for InternPool {
    fn default() -> Self {
        Self::new()
    }
}

/// A flat arena for storing AST nodes.
///
/// # Example
/// ```
/// use shahin::intern::{Arena, NodeId};
///
/// let mut arena = Arena::new();
/// let id = arena.alloc(42);
/// assert_eq!(*arena.get(id), 42);
/// ```
#[derive(Debug, Clone)]
pub struct Arena<T> {
    nodes: Vec<T>,
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Arena { nodes: Vec::new() }
    }

    pub fn with_capacity(cap: usize) -> Self {
        Arena { nodes: Vec::with_capacity(cap) }
    }

    /// Allocate a node and return its `NodeId`.
    pub fn alloc(&mut self, node: T) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(node);
        id
    }

    /// Get an immutable reference to a node.
    pub fn get(&self, id: NodeId) -> &T {
        &self.nodes[id.0]
    }

    /// Get a mutable reference to a node.
    /// Restricted to Phase 1 migration; will be removed when AST becomes immutable.
    pub fn get_mut(&mut self, id: NodeId) -> &mut T {
        &mut self.nodes[id.0]
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &T)> {
        self.nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (NodeId(i), n))
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// A span of source code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub file_id: FileId,
}

impl Span {
    pub fn new(
        start_line: usize,
        start_column: usize,
        end_line: usize,
        end_column: usize,
        file_id: FileId,
    ) -> Self {
        Span {
            start_line,
            start_column,
            end_line,
            end_column,
            file_id,
        }
    }

    /// A dummy span for use during migration (Phase 1).
    /// Should be replaced with real spans in all final code.
    pub fn dummy() -> Self {
        Span {
            start_line: 0,
            start_column: 0,
            end_line: 0,
            end_column: 0,
            file_id: FileId(0),
        }
    }
}

/// A table mapping `SpanId` to `Span`.
#[derive(Debug, Clone)]
pub struct SpanTable {
    spans: Vec<Span>,
}

impl SpanTable {
    pub fn new() -> Self {
        SpanTable { spans: Vec::new() }
    }

    pub fn alloc(&mut self, span: Span) -> SpanId {
        let id = SpanId(self.spans.len());
        self.spans.push(span);
        id
    }

    pub fn get(&self, id: SpanId) -> &Span {
        &self.spans[id.0]
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }
}

impl Default for SpanTable {
    fn default() -> Self {
        Self::new()
    }
}
