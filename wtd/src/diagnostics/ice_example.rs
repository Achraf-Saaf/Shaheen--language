// T2.5: First Real ICE Example
// Demonstrates replacing panic with structured ICE
// This is an example module showing the pattern for ICE replacement

use crate::diagnostics::{Ice, IceCode, CompilerStage, CompilerPipeline, DiagnosticFormatter};

/// Example function that would previously use panic
/// Now uses structured ICE with proper reporting
pub fn example_type_resolution(type_name: &str) -> Result<String, String> {
    // OLD CODE (before ICE):
    // if type_name.is_empty() {
    //     panic!("Type name cannot be empty");
    // }
    
    // NEW CODE (with ICE):
    if type_name.is_empty() {
        let ice = Ice::new(
            IceCode::TypeInferenceFailure,
            CompilerStage::SemanticAnalysis,
            "Type name cannot be empty"
        )
        .with_suggestion("Provide a valid type name")
        .with_pipeline(CompilerPipeline::Arena);
        
        let formatter = DiagnosticFormatter::new();
        let formatted = formatter.format_ice(&ice);
        
        // Log the ICE
        eprintln!("{}", formatted);
        
        // Return error instead of panicking
        return Err(formatted);
    }
    
    Ok(type_name.to_string())
}

/// Example function showing ICE with file context
pub fn example_struct_field_access(struct_name: &str, field_name: &str) -> Result<String, String> {
    if struct_name.is_empty() {
        let ice = Ice::new(
            IceCode::UnexpectedTypeId,
            CompilerStage::SemanticAnalysis,
            format!("Cannot access field '{}' on empty struct name", field_name)
        )
        .with_source_file("example.sha")
        .with_span(crate::diagnostics::IceSpan::new(
            10, 10, 5, 15, "struct_name.field_name"
        ))
        .with_suggestion("Check that the struct is properly defined")
        .with_bug_report_url("https://github.com/shahin-lang/shahin/issues");
        
        let formatter = DiagnosticFormatter::new();
        let formatted = formatter.format_ice(&ice);
        
        eprintln!("{}", formatted);
        return Err(formatted);
    }
    
    Ok(format!("{}.{}", struct_name, field_name))
}

/// Example showing ICE in arena operations
pub fn example_arena_lookup(arena_id: usize) -> Result<String, String> {
    if arena_id == 0 {
        let ice = Ice::new(
            IceCode::ArenaCorruption,
            CompilerStage::Arena,
            "Invalid arena ID: 0 is reserved"
        )
        .with_suggestion("Use a valid arena ID from the arena allocator")
        .with_pipeline(CompilerPipeline::Arena);
        
        let formatter = DiagnosticFormatter::new();
        let formatted = formatter.format_ice(&ice);
        
        eprintln!("{}", formatted);
        return Err(formatted);
    }
    
    Ok(format!("Arena lookup successful for ID {}", arena_id))
}

/// Example showing the difference between old panic and new ICE
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ice_example_type_resolution() {
        // This should return an error with ICE message, not panic
        let result = example_type_resolution("");
        
        assert!(result.is_err());
        let error_msg = result.unwrap_err();
        assert!(error_msg.contains("ICE0201")); // TypeInferenceFailure
        assert!(error_msg.contains("Type name cannot be empty"));
    }

    #[test]
    fn test_ice_example_struct_field_access() {
        let result = example_struct_field_access("", "field");
        
        assert!(result.is_err());
        let error_msg = result.unwrap_err();
        assert!(error_msg.contains("ICE0200")); // UnexpectedTypeId
        assert!(error_msg.contains("Cannot access field"));
    }

    #[test]
    fn test_ice_example_arena_lookup() {
        let result = example_arena_lookup(0);
        
        assert!(result.is_err());
        let error_msg = result.unwrap_err();
        assert!(error_msg.contains("ICE0500")); // ArenaCorruption
        assert!(error_msg.contains("Invalid arena ID"));
    }

    #[test]
    fn test_ice_example_success() {
        let result = example_type_resolution("MyType");
        assert!(result.is_ok());
        
        let result = example_struct_field_access("MyStruct", "field");
        assert!(result.is_ok());
        
        let result = example_arena_lookup(1);
        assert!(result.is_ok());
    }
}
