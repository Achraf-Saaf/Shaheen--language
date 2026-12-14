fn main() {
    let source_str = "Ù†Øµ";
    let arabic_str = "نص";
    eprintln!("source_str bytes: {:02x?}", source_str.as_bytes());
    eprintln!("arabic_str bytes: {:02x?}", arabic_str.as_bytes());
    eprintln!("equal: {}", source_str == arabic_str);
    eprintln!("source_str chars:");
    for c in source_str.chars() {
        eprintln!("  U+{:04X} '{}'", c as u32, c);
    }
    eprintln!("arabic_str chars:");
    for c in arabic_str.chars() {
        eprintln!("  U+{:04X} '{}'", c as u32, c);
    }
}
