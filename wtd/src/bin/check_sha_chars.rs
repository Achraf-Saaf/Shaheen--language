fn main() {
    let content = std::fs::read_to_string("compiler/combined.sha").unwrap();
    let lines: Vec<&str> = content.split('\n').collect();
    // Show chars for a function declaration line
    for (li, line) in lines.iter().enumerate() {
        if line.contains("حالة_جديدة") || line.contains("Ù†Øµ") {
            eprintln!("Line {}: {}", li + 1, line);
            for (j, c) in line.chars().enumerate() {
                if c as u32 > 127 {
                    eprintln!("  char[{}]: U+{:04X} '{}'", j, c as u32, c);
                }
            }
        }
    }
}
