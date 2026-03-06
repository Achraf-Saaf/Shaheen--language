//! Qamar Utilities
//! 
//! Helper utilities for the Qamar LLVM backend.

/// أداة لتطهير المعرفات العربية وتحويلها لأسماء متوافقة مع LLVM
pub struct NameSanitizer;

impl NameSanitizer {
    pub fn sanitize(name: &str) -> String {
        let mut result = String::new();
        result.push_str("w_");
        for c in name.chars() {
            if c.is_ascii_alphanumeric() || c == '_' {
                result.push(c);
            } else {
                result.push_str(&format!("x{:x}", c as u32));
            }
        }
        if result.len() > 2 && result.chars().nth(2).map_or(false, |c| c.is_ascii_digit()) {
            result.insert(2, '_');
        }
        result
    }
}
