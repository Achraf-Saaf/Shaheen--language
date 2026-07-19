//! Property System & Value Categories for Shahin MIR.
//!
//! This module provides:
//! - Value Categories: LValue, RValue, XValue, Move, Temporary
//! - Function Properties: Pure, Const, Inline, Cold, Hot, NoReturn, NoPanic, Recursive, TailRecursive, Deterministic, Allocates, ReadsMemory, WritesMemory, ThreadSafe

use std::collections::HashSet;

// ============================================================================
// Value Categories
// ============================================================================

/// Value categories for expressions in MIR.
/// These categories help determine ownership and lifetime behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueCategory {
    /// LValue: A location that can be read from and written to.
    /// Example: Variables, struct fields, array elements.
    LValue,
    
    /// RValue: A temporary value that can be read from.
    /// Example: Literals, arithmetic results.
    RValue,
    
    /// XValue: An expiring value (about to be moved or destroyed).
    /// Example: Return values, function results.
    XValue,
    
    /// Move: A value being moved (ownership transfer).
    /// Example: Move semantics for non-Copy types.
    Move,
    
    /// Temporary: A temporary value with short lifetime.
    /// Example: Intermediate computation results.
    Temporary,
}

impl ValueCategory {
    /// Check if this category can be read from.
    pub fn is_readable(&self) -> bool {
        matches!(self, ValueCategory::LValue | ValueCategory::RValue | ValueCategory::XValue | ValueCategory::Temporary)
    }
    
    /// Check if this category can be written to.
    pub fn is_writable(&self) -> bool {
        matches!(self, ValueCategory::LValue)
    }
    
    /// Check if this category involves ownership transfer.
    pub fn is_move(&self) -> bool {
        matches!(self, ValueCategory::Move | ValueCategory::XValue)
    }
    
    /// Check if this is a temporary value.
    pub fn is_temporary(&self) -> bool {
        matches!(self, ValueCategory::RValue | ValueCategory::Temporary)
    }
}

// ============================================================================
// Function Properties
// ============================================================================

/// Function properties that describe behavior and characteristics.
/// These properties are used for optimization and verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FunctionProperty {
    /// Pure: No side effects, deterministic, referentially transparent.
    Pure,
    
    /// Const: Can be evaluated at compile time.
    Const,
    
    /// Inline: Should be inlined at call sites.
    Inline,
    
    /// Cold: Rarely called (optimization hint).
    Cold,
    
    /// Hot: Frequently called (optimization hint).
    Hot,
    
    /// NoReturn: Never returns (e.g., panic, exit).
    NoReturn,
    
    /// NoPanic: Guaranteed not to panic.
    NoPanic,
    
    /// Recursive: May call itself directly or indirectly.
    Recursive,
    
    /// TailRecursive: Uses tail recursion (can be optimized to loop).
    TailRecursive,
    
    /// Deterministic: Always produces the same output for same input.
    Deterministic,
    
    /// Allocates: May allocate memory on the heap.
    Allocates,
    
    /// ReadsMemory: May read from memory (not just parameters).
    ReadsMemory,
    
    /// WritesMemory: May write to memory (not just locals).
    WritesMemory,
    
    /// ThreadSafe: Safe to call from multiple threads simultaneously.
    ThreadSafe,
}

impl FunctionProperty {
    /// Check if this property affects optimization.
    pub fn affects_optimization(&self) -> bool {
        matches!(
            self,
            FunctionProperty::Pure
                | FunctionProperty::Const
                | FunctionProperty::Inline
                | FunctionProperty::Cold
                | FunctionProperty::Hot
                | FunctionProperty::TailRecursive
                | FunctionProperty::NoReturn
        )
    }
    
    /// Check if this property affects memory safety.
    pub fn affects_memory_safety(&self) -> bool {
        matches!(
            self,
            FunctionProperty::Allocates
                | FunctionProperty::ReadsMemory
                | FunctionProperty::WritesMemory
                | FunctionProperty::ThreadSafe
        )
    }
    
    /// Check if this property affects control flow.
    pub fn affects_control_flow(&self) -> bool {
        matches!(self, FunctionProperty::NoReturn | FunctionProperty::Recursive | FunctionProperty::TailRecursive)
    }
}

/// Set of function properties.
#[derive(Debug, Clone, Default)]
pub struct FunctionProperties {
    properties: HashSet<FunctionProperty>,
}

impl FunctionProperties {
    /// Create a new empty property set.
    pub fn new() -> Self {
        FunctionProperties {
            properties: HashSet::new(),
        }
    }
    
    /// Add a property.
    pub fn add(&mut self, property: FunctionProperty) {
        self.properties.insert(property);
    }
    
    /// Remove a property.
    pub fn remove(&mut self, property: FunctionProperty) {
        self.properties.remove(&property);
    }
    
    /// Check if a property is set.
    pub fn has(&self, property: FunctionProperty) -> bool {
        self.properties.contains(&property)
    }
    
    /// Get all properties.
    pub fn properties(&self) -> &HashSet<FunctionProperty> {
        &self.properties
    }
    
    /// Check if the function is pure.
    pub fn is_pure(&self) -> bool {
        self.has(FunctionProperty::Pure)
    }
    
    /// Check if the function is const.
    pub fn is_const(&self) -> bool {
        self.has(FunctionProperty::Const)
    }
    
    /// Check if the function should be inlined.
    pub fn should_inline(&self) -> bool {
        self.has(FunctionProperty::Inline)
    }
    
    /// Check if the function is cold.
    pub fn is_cold(&self) -> bool {
        self.has(FunctionProperty::Cold)
    }
    
    /// Check if the function is hot.
    pub fn is_hot(&self) -> bool {
        self.has(FunctionProperty::Hot)
    }
    
    /// Check if the function never returns.
    pub fn never_returns(&self) -> bool {
        self.has(FunctionProperty::NoReturn)
    }
    
    /// Check if the function is thread-safe.
    pub fn is_thread_safe(&self) -> bool {
        self.has(FunctionProperty::ThreadSafe)
    }
    
    /// Check if the function allocates memory.
    pub fn allocates(&self) -> bool {
        self.has(FunctionProperty::Allocates)
    }
    
    /// Check if the function is recursive.
    pub fn is_recursive(&self) -> bool {
        self.has(FunctionProperty::Recursive)
    }
    
    /// Check if the function is tail-recursive.
    pub fn is_tail_recursive(&self) -> bool {
        self.has(FunctionProperty::TailRecursive)
    }
    
    /// Validate property consistency.
    /// Returns errors if properties are inconsistent.
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        
        // Pure implies no side effects
        if self.is_pure() {
            if self.allocates() {
                errors.push("Pure function cannot allocate memory".to_string());
            }
            if self.writes_memory() {
                errors.push("Pure function cannot write memory".to_string());
            }
        }
        
        // Const implies pure
        if self.is_const() && !self.is_pure() {
            errors.push("Const function must be pure".to_string());
        }
        
        // NoReturn implies not tail-recursive
        if self.never_returns() && self.is_tail_recursive() {
            errors.push("NoReturn function cannot be tail-recursive".to_string());
        }
        
        // TailRecursive implies recursive
        if self.is_tail_recursive() && !self.is_recursive() {
            errors.push("TailRecursive function must be recursive".to_string());
        }
        
        // Cold and Hot are mutually exclusive
        if self.is_cold() && self.is_hot() {
            errors.push("Function cannot be both cold and hot".to_string());
        }
        
        errors
    }
    
    /// Check if the function writes memory.
    pub fn writes_memory(&self) -> bool {
        self.has(FunctionProperty::WritesMemory)
    }
    
    /// Check if the function reads memory.
    pub fn reads_memory(&self) -> bool {
        self.has(FunctionProperty::ReadsMemory)
    }
}

impl std::fmt::Display for FunctionProperty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FunctionProperty::Pure => write!(f, "خالص"),
            FunctionProperty::Const => write!(f, "ثابت"),
            FunctionProperty::Inline => write!(f, "مضمن"),
            FunctionProperty::Cold => write!(f, "بارد"),
            FunctionProperty::Hot => write!(f, "ساخن"),
            FunctionProperty::NoReturn => write!(f, "لا_يعود"),
            FunctionProperty::NoPanic => write!(f, "لا_يذعر"),
            FunctionProperty::Recursive => write!(f, "تكراري"),
            FunctionProperty::TailRecursive => write!(f, "تكراري_ذيلي"),
            FunctionProperty::Deterministic => write!(f, "حتمي"),
            FunctionProperty::Allocates => write!(f, "يخصص"),
            FunctionProperty::ReadsMemory => write!(f, "يقرأ_الذاكرة"),
            FunctionProperty::WritesMemory => write!(f, "يكتب_الذاكرة"),
            FunctionProperty::ThreadSafe => write!(f, "آمن_للمؤشرات"),
        }
    }
}

// ============================================================================
// Expression Properties
// ============================================================================

/// Properties for expressions in MIR.
#[derive(Debug, Clone)]
pub struct ExpressionProperties {
    /// Value category of this expression.
    pub category: ValueCategory,
    /// Whether this expression has side effects.
    pub has_side_effects: bool,
    /// Whether this expression can panic.
    pub can_panic: bool,
    /// Whether this expression allocates memory.
    pub allocates: bool,
}

impl Default for ExpressionProperties {
    fn default() -> Self {
        ExpressionProperties {
            category: ValueCategory::RValue,
            has_side_effects: false,
            can_panic: false,
            allocates: false,
        }
    }
}

impl ExpressionProperties {
    /// Create new expression properties.
    pub fn new(category: ValueCategory) -> Self {
        ExpressionProperties {
            category,
            has_side_effects: false,
            can_panic: false,
            allocates: false,
        }
    }
    
    /// Mark as having side effects.
    pub fn with_side_effects(mut self) -> Self {
        self.has_side_effects = true;
        self
    }
    
    /// Mark as potentially panicking.
    pub fn with_panic(mut self) -> Self {
        self.can_panic = true;
        self
    }
    
    /// Mark as allocating memory.
    pub fn with_allocation(mut self) -> Self {
        self.allocates = true;
        self
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_value_category_readable() {
        assert!(ValueCategory::LValue.is_readable());
        assert!(ValueCategory::RValue.is_readable());
        assert!(!ValueCategory::Move.is_readable());
    }
    
    #[test]
    fn test_value_category_writable() {
        assert!(ValueCategory::LValue.is_writable());
        assert!(!ValueCategory::RValue.is_writable());
    }
    
    #[test]
    fn test_value_category_move() {
        assert!(ValueCategory::Move.is_move());
        assert!(ValueCategory::XValue.is_move());
        assert!(!ValueCategory::LValue.is_move());
    }
    
    #[test]
    fn test_function_properties_add() {
        let mut props = FunctionProperties::new();
        props.add(FunctionProperty::Pure);
        assert!(props.is_pure());
    }
    
    #[test]
    fn test_function_properties_validate_pure() {
        let mut props = FunctionProperties::new();
        props.add(FunctionProperty::Pure);
        props.add(FunctionProperty::Allocates);
        
        let errors = props.validate();
        assert!(!errors.is_empty());
        assert!(errors.iter().any(|e| e.contains("Pure function cannot allocate")));
    }
    
    #[test]
    fn test_function_properties_validate_const() {
        let mut props = FunctionProperties::new();
        props.add(FunctionProperty::Const);
        // Const implies pure, so this should be valid
        let errors = props.validate();
        assert!(errors.iter().any(|e| e.contains("Const function must be pure")));
    }
    
    #[test]
    fn test_function_properties_validate_tail_recursive() {
        let mut props = FunctionProperties::new();
        props.add(FunctionProperty::TailRecursive);
        // TailRecursive implies recursive
        let errors = props.validate();
        assert!(errors.iter().any(|e| e.contains("TailRecursive function must be recursive")));
    }
    
    #[test]
    fn test_function_properties_mutually_exclusive() {
        let mut props = FunctionProperties::new();
        props.add(FunctionProperty::Cold);
        props.add(FunctionProperty::Hot);
        
        let errors = props.validate();
        assert!(!errors.is_empty());
        assert!(errors.iter().any(|e| e.contains("cannot be both cold and hot")));
    }
    
    #[test]
    fn test_expression_properties() {
        let props = ExpressionProperties::new(ValueCategory::RValue)
            .with_side_effects()
            .with_panic();
        
        assert_eq!(props.category, ValueCategory::RValue);
        assert!(props.has_side_effects);
        assert!(props.can_panic);
        assert!(!props.allocates);
    }
}
