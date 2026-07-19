fn main() {
    let content = std::fs::read_to_string("src/ast_to_mir.rs").unwrap();
    let lines: Vec<&str> = content.split('\n').collect();
    // Line index 1169-1177 (0-indexed)
    for i in 1168..=1177 {
        if i < lines.len() {
            eprintln!("Line {}: {}", i + 1, lines[i]);
            // Show bytes of each string literal
            for (j, c) in lines[i].chars().enumerate() {
                if c as u32 > 127 {
                    eprintln!("  char[{}]: U+{:04X}", j, c as u32);
                }
            }
        }
    }
}
