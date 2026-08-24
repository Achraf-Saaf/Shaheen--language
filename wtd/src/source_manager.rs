// ═══════════════════════════════════════════════════════════════════════
// SourceManager — THE SINGLE SOURCE OF TRUTH
//
// All byte→line/column conversion MUST go through SourceManager.
// No new code should compute line/column directly.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;
use std::path::PathBuf;

// ═══════════════════════════════════════════════════════════════════════
// FileId — opaque handle (AtomicU32 supports parallel compilation later)
// ═══════════════════════════════════════════════════════════════════════

use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId(u32);

static NEXT_FILE_ID: AtomicU32 = AtomicU32::new(1);

impl FileId {
    pub fn new() -> Self {
        let id = NEXT_FILE_ID.fetch_add(1, Ordering::Relaxed);
        Self(id)
    }

    pub const fn from_u32(v: u32) -> Self {
        Self(v)
    }

    pub fn as_u32(self) -> u32 {
        self.0
    }
}

impl Default for FileId {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// BytePos — absolute byte offset within a SourceFile
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BytePos(pub u32);

impl BytePos {
    pub const fn from_u32(v: u32) -> Self {
        Self(v)
    }

    pub fn as_u32(self) -> u32 {
        self.0
    }

    pub fn as_usize(self) -> usize {
        self.0 as usize
    }
}

impl From<u32> for BytePos {
    fn from(v: u32) -> Self {
        Self(v)
    }
}

// ═══════════════════════════════════════════════════════════════════════
// SourceSpan — range anchored to a specific source file
// ═══════════════════════════════════════════════════════════════════════

// SourceSpan is `Copy` because it is tiny (FileId + 2 x BytePos = 12 bytes)
// and will be passed by value thousands of times during AST construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    pub file: FileId,
    pub start: BytePos,
    pub end: BytePos,
}

impl SourceSpan {
    pub const fn new(file: FileId, start: BytePos, end: BytePos) -> Self {
        Self { file, start, end }
    }

    /// Sentinel — only for Default, tests, or compiler-synthesized nodes.
    /// ⚠ Must NEVER reach display/snippet/line_col/Diagnostics/MIR/Backend.
    pub const UNKNOWN: SourceSpan = SourceSpan {
        file: FileId::from_u32(0),
        start: BytePos(0),
        end: BytePos(0),
    };

    /// Combine two spans in the same file into one covering both.
    ///
    /// Examples:
    /// - BinaryExpression `a + b` → combine(a.span, b.span)
    /// - IfStatement `اذا (شرط) { }` → combine(if_token_span, rbrace_span)
    /// - CallExpression `f(a, b)` → combine(lparen_span, rparen_span)
    /// - MatchExpression → combine(match_token_span, last_arm_span)
    /// - Assignment `س = 5` → combine(var_span, value_span)
    /// - Block `{ stmt1; stmt2 }` → combine(lbrace_span, rbrace_span)
    pub fn combine(a: SourceSpan, b: SourceSpan) -> SourceSpan {
        debug_assert!(a.file == b.file, "SourceSpan::combine: mismatched files");
        SourceSpan {
            file: a.file,
            start: if a.start < b.start { a.start } else { b.start },
            end: if a.end > b.end { a.end } else { b.end },
        }
    }
}

impl Default for SourceSpan {
    fn default() -> Self {
        SourceSpan::UNKNOWN
    }
}

// ═══════════════════════════════════════════════════════════════════════
// SpanFactory — minimal interface for Parser to create SourceSpans
// ═══════════════════════════════════════════════════════════════════════

/// Trait that produces SourceSpan values without exposing SourceManager internals.
/// Parser injects this instead of a raw `&mut SourceManager`.
pub trait SpanFactory {
    fn make_span(&self, start: BytePos, end: BytePos) -> SourceSpan;
    fn file_id(&self) -> FileId;
}

// ═══════════════════════════════════════════════════════════════════════
// LineColumn — human-readable position (for diagnostics only)
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineColumn {
    pub line: u32,   // 1-based
    pub column: u32, // 1-based, in bytes
}

impl LineColumn {
    pub const fn new(line: u32, column: u32) -> Self {
        Self { line, column }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// SourceFile — owns the text and precomputed line offsets
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub id: FileId,
    pub path: PathBuf,
    pub source: String,
    pub source_len: BytePos,
    line_offsets: Vec<BytePos>,
}

impl SourceFile {
    pub fn new(path: PathBuf, source: String) -> Self {
        let id = FileId::new();
        let source_len = BytePos::from_u32(source.len() as u32);

        // Build line offset table: byte position of each line's start.
        // The first line always starts at offset 0.
        let mut line_offsets = Vec::new();
        line_offsets.push(BytePos::from_u32(0));
        for (i, _) in source.bytes().enumerate() {
            if source.as_bytes()[i] == b'\n' {
                line_offsets.push(BytePos::from_u32(i as u32 + 1));
            }
        }

        Self {
            id,
            path,
            source,
            source_len,
            line_offsets,
        }
    }

    /// Convert BytePos → (line, column). Uses binary search on line_offsets.
    /// Returns (1-based line, 1-based column).
    pub fn line_col(&self, pos: BytePos) -> Option<LineColumn> {
        let pos_u32 = pos.0;
        if pos_u32 > self.source_len.0 {
            return None;
        }

        let line_idx = match self.line_offsets.binary_search(&pos) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };

        let line_start = self.line_offsets[line_idx].0;
        let col = pos_u32.saturating_sub(line_start) + 1;
        Some(LineColumn::new(line_idx as u32 + 1, col))
    }

    /// Extract a snippet of source text for the given byte range.
    pub fn snippet(&self, start: BytePos, end: BytePos) -> Option<&str> {
        let s = start.0 as usize;
        let e = end.0 as usize;
        if e > self.source.len() || s > e {
            return None;
        }
        self.source.get(s..e)
    }

    /// Return the line text (without newline) for a given byte position.
    pub fn line_text(&self, pos: BytePos) -> Option<&str> {
        let (line_start, line_end) = self.line_range(pos)?;
        self.source.get(line_start..line_end)
    }

    /// Return byte range of the line containing `pos`.
    fn line_range(&self, pos: BytePos) -> Option<(usize, usize)> {
        let pos_u32 = pos.0;
        if pos_u32 > self.source_len.0 {
            return None;
        }

        let line_idx = match self.line_offsets.binary_search(&pos) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };

        let line_start = self.line_offsets[line_idx].0 as usize;
        let line_end = if line_idx + 1 < self.line_offsets.len() {
            let next_start = self.line_offsets[line_idx + 1].0 as usize;
            // Strip trailing newline
            if next_start > 0 && self.source.as_bytes().get(next_start - 1) == Some(&b'\n') {
                next_start - 1
            } else {
                next_start
            }
        } else {
            self.source.len()
        };

        Some((line_start, line_end))
    }
}

// ═══════════════════════════════════════════════════════════════════════
// SourceManager — owns all SourceFiles, provides resolution API
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct SourceManager {
    files: HashMap<FileId, SourceFile>,
    path_index: HashMap<PathBuf, FileId>,
}

impl SourceManager {
    pub fn new() -> Self {
        Self {
            files: HashMap::new(),
            path_index: HashMap::new(),
        }
    }

    /// Add a new source file, returning its FileId.
    pub fn add_file(&mut self, path: PathBuf, source: String) -> FileId {
        let file = SourceFile::new(path.clone(), source);
        let id = file.id;
        self.path_index.insert(path, id);
        self.files.insert(id, file);
        id
    }

    /// Register a source file under an externally supplied FileId (e.g. the one
    /// a parser was created with), so the file is findable during conversion.
    pub fn add_file_with_id(&mut self, id: FileId, path: PathBuf, source: String) {
        let mut file = SourceFile::new(path.clone(), source);
        file.id = id;
        self.path_index.insert(path, id);
        self.files.insert(id, file);
    }

    /// Remove a file by FileId.
    pub fn remove(&mut self, id: FileId) {
        if let Some(file) = self.files.remove(&id) {
            self.path_index.remove(&file.path);
        }
    }

    /// Look up a file by path (exact match).
    pub fn lookup_path(&self, path: &PathBuf) -> Option<FileId> {
        self.path_index.get(path).copied()
    }

    /// Get a reference to a SourceFile by FileId.
    pub fn get(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(&id)
    }

    /// Convert SourceSpan → (line, column) pair.
    pub fn line_col(&self, span: SourceSpan) -> Option<LineColumn> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to line_col");
        self.files
            .get(&span.file)
            .and_then(|f| f.line_col(span.start))
    }

    /// Extract source snippet for a SourceSpan.
    pub fn snippet(&self, span: SourceSpan) -> Option<&str> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to snippet");
        self.files
            .get(&span.file)
            .and_then(|f| f.snippet(span.start, span.end))
    }

    /// Get the line text for a given SourceSpan start position.
    pub fn line_text(&self, span: SourceSpan) -> Option<&str> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to line_text");
        self.files
            .get(&span.file)
            .and_then(|f| f.line_text(span.start))
    }

    /// Format a SourceSpan for diagnostics output.
    ///
    /// Produces something like:
    /// ```text
    /// main.sha:15:8
    /// 15 | اطبع(س + )
    ///               ^
    /// ```
    pub fn display(&self, span: SourceSpan) -> Option<String> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to display");
        let file = self.files.get(&span.file)?;
        let lc = file.line_col(span.start)?;
        let line_text = file.line_text(span.start)?;
        let path_display = file.path.to_string_lossy();

        let end_col = file.line_col(span.end).unwrap_or(LineColumn::new(lc.line, lc.column)).column;
        let underline_len = if lc.column <= end_col {
            (end_col - lc.column).max(1) as usize
        } else {
            1
        };

        let underline = " ".repeat((lc.column - 1) as usize) + &"^".repeat(underline_len);

        Some(format!(
            "{}:{}:{}\n{} | {}\n{}",
            path_display, lc.line, lc.column, lc.line, line_text, underline
        ))
    }

    /// Total number of files managed.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl Default for SourceManager {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Tests
// ═══════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_add_and_get_file() {
        let mut sm = SourceManager::new();
        let id = sm.add_file(
            PathBuf::from("test.sha"),
            "محتوى الملف".to_string(),
        );
        let file = sm.get(id).expect("should find file");
        assert_eq!(file.path.to_str(), Some("test.sha"));
        assert_eq!(file.source, "محتوى الملف");
        assert_eq!(file.id, id);
    }

    #[test]
    fn test_line_col_single_line() {
        let mut sm = SourceManager::new();
        let id = sm.add_file(
            PathBuf::from("a.sha"),
            "مرحبا بالعالم".to_string(),
        );
        let span = SourceSpan::new(id, BytePos::from_u32(0), BytePos::from_u32(3));
        let lc = sm.line_col(span).expect("should compute line/col");
        assert_eq!(lc.line, 1);
        assert_eq!(lc.column, 1);
    }

    #[test]
    fn test_line_col_multi_line() {
        let mut sm = SourceManager::new();
        let source = "السطر الأول\nالسطر الثاني\nالسطر الثالث\n";
        let id = sm.add_file(PathBuf::from("b.sha"), source.to_string());

        let second_line_start = BytePos::from_u32(
            source.find('\n').unwrap() as u32 + 1,
        );
        let span = SourceSpan::new(id, second_line_start, second_line_start);
        let lc = sm.line_col(span).expect("should compute line/col");
        assert_eq!(lc.line, 2);
        assert_eq!(lc.column, 1);
    }

    #[test]
    fn test_line_col_middle_of_line() {
        let mut sm = SourceManager::new();
        let id = sm.add_file(
            PathBuf::from("c.sha"),
            "ABCD\nEFGH".to_string(),
        );
        // 'F' is at byte offset 6 (0-4 = "ABCD\n", 5 = 'E', 6 = 'F')
        let pos_f = BytePos::from_u32(6);
        let span = SourceSpan::new(id, pos_f, pos_f);
        let lc = sm.line_col(span).expect("should compute line/col");
        assert_eq!(lc.line, 2);
        assert_eq!(lc.column, 2);
    }

    #[test]
    fn test_snippet() {
        let mut sm = SourceManager::new();
        let source = "مرحبا بالعالم".to_string();
        let id = sm.add_file(PathBuf::from("d.sha"), source.clone());
        let span = SourceSpan::new(id, BytePos::from_u32(0), BytePos::from_u32(source.len() as u32));
        let snippet = sm.snippet(span).expect("should extract snippet");
        assert_eq!(snippet, "مرحبا بالعالم");
    }

    #[test]
    fn test_line_text() {
        let mut sm = SourceManager::new();
        let source = "line1\nline2\nline3\n";
        let id = sm.add_file(PathBuf::from("e.sha"), source.to_string());

        let second_line = BytePos::from_u32(source.find('\n').unwrap() as u32 + 1);
        let span = SourceSpan::new(id, second_line, second_line);
        let text = sm.line_text(span).expect("should get line text");
        assert_eq!(text, "line2");
    }

    #[test]
    fn test_lookup_path() {
        let mut sm = SourceManager::new();
        let path = PathBuf::from("main.sha");
        let id = sm.add_file(path.clone(), "code".to_string());
        let found = sm.lookup_path(&path);
        assert_eq!(found, Some(id));
    }

    #[test]
    fn test_remove_file() {
        let mut sm = SourceManager::new();
        let id = sm.add_file(PathBuf::from("tmp.sha"), "x".to_string());
        assert_eq!(sm.len(), 1);
        sm.remove(id);
        assert_eq!(sm.len(), 0);
        assert!(sm.get(id).is_none());
    }

    #[test]
    fn test_file_id_sequential() {
        let id1 = FileId::new();
        let id2 = FileId::new();
        assert!(id2.as_u32() > id1.as_u32());
    }

    #[test]
    fn test_empty_manager() {
        let sm = SourceManager::new();
        assert!(sm.is_empty());
        assert_eq!(sm.len(), 0);
    }

    #[test]
    fn test_display_simple() {
        let mut sm = SourceManager::new();
        let id = sm.add_file(
            PathBuf::from("main.sha"),
            "اطبع(س + ص)".to_string(),
        );
        // Point to '(' at byte 5 (0-4 = "اطبع")
        let span = SourceSpan::new(id, BytePos::from_u32(5), BytePos::from_u32(6));
        let out = sm.display(span).expect("display should work");
        assert!(out.contains("main.sha:1:6"));
        assert!(out.contains("1 | اطبع(س + ص)"));
        assert!(out.contains("^"));
    }

    #[test]
    fn test_display_span_across_lines() {
        let mut sm = SourceManager::new();
        let source = "السطر الأول\nالسطر الثاني\nالسطر الثالث\n";
        let id = sm.add_file(PathBuf::from("test.sha"), source.to_string());
        // Underline the entire second line
        let second_line_start = BytePos::from_u32(
            source.find('\n').unwrap() as u32 + 1,
        );
        let third_line_start = BytePos::from_u32(
            source.find('\n').unwrap() as u32 + 1 + source[second_line_start.0 as usize..].find('\n').unwrap() as u32,
        );
        let span = SourceSpan::new(id, second_line_start, third_line_start);
        let out = sm.display(span).expect("display should work");
        assert!(out.contains("test.sha:2:1"));
        assert!(out.contains("2 | السطر الثاني"));
        assert!(out.contains("^^^^^"));
    }

    #[test]
    fn test_source_span_is_copy() {
        let id = FileId::new();
        let s1 = SourceSpan::new(id, BytePos::from_u32(0), BytePos::from_u32(5));
        let s2 = s1; // Copy, not move
        assert_eq!(s1, s2);
    }

    #[test]
    fn test_byte_pos_ordering() {
        let a = BytePos::from_u32(5);
        let b = BytePos::from_u32(10);
        assert!(a < b);
        assert!(b > a);
        assert_eq!(a, a);
    }
}
