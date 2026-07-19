//! Qamar Memory Management
//!
//! This module implements smart memory allocation strategies, choosing
//! between stack and heap based on size and escape analysis.

use crate::qamar::ir_generator::{IrGenerator, IrType, IrValue};
use crate::semantic::{AllocationMode, EscapeStatus, Lifetime};

/// Information about a memory allocation
#[derive(Debug, Clone)]
pub struct AllocationInfo {
    /// The IR value representing the pointer to the allocated memory
    pub ptr: IrValue,
    /// The mode used for allocation
    pub mode: AllocationMode,
    /// Size in bytes
    pub size: u64,
    /// Lifetime of the allocation
    pub lifetime: Lifetime,
    /// Whether it was allocated on the stack
    pub is_stack_allocated: bool,
    /// Variable name
    pub name: String,
}

/// Smart Memory Manager for Qamar
pub struct QamarMemoryManager {
    /// Allocation mode
    mode: AllocationMode,
    /// Tracking stack size for simple limits
    stack_size_used: u64,
    /// Stack limit (default 8KB)
    stack_limit: u64,
}

impl QamarMemoryManager {
    /// Create a new memory manager
    pub fn new(mode: AllocationMode) -> Self {
        let stack_limit = match mode {
            AllocationMode::Performance {
                stack_size_limit, ..
            } => stack_size_limit as u64,
            _ => 8 * 1024,
        };

        Self {
            mode,
            stack_size_used: 0,
            stack_limit,
        }
    }

    /// Smart allocation - chooses between stack and heap
    #[allow(dead_code)]
    pub fn smart_allocate(
        &mut self,
        name: &str,
        ty: &IrType,
        escape: EscapeStatus,
        generator: &mut IrGenerator,
    ) -> AllocationInfo {
        let size = self.get_type_size(ty);

        // Strategy:
        // 1. If it escapes, it MUST be on heap (or arena/pool if specified).
        // 2. If it's too large, move to heap.
        // 3. Otherwise, prefer stack for performance.

        match self.mode {
            AllocationMode::Performance {
                prefer_stack,
                enable_arenas,
                enable_pools,
                ..
            } => {
                if prefer_stack
                    && escape == EscapeStatus::NoEscape
                    && size <= 2048
                    && (self.stack_size_used + size) <= self.stack_limit
                {
                    self.allocate_stack(name, ty, size, generator)
                } else if enable_arenas && size <= 4096 {
                    self.allocate_from_arena(name, ty, size, generator)
                } else if enable_pools {
                    self.allocate_from_pool(name, ty, size, generator)
                } else {
                    self.allocate_heap(name, ty, size, generator)
                }
            }
            _ => {
                let should_stack = escape == EscapeStatus::NoEscape
                    && size <= 1024
                    && (self.stack_size_used + size) <= self.stack_limit;

                if should_stack {
                    self.allocate_stack(name, ty, size, generator)
                } else {
                    self.allocate_heap(name, ty, size, generator)
                }
            }
        }
    }

    /// Allocate on the stack using alloca
    #[allow(dead_code)]
    fn allocate_stack(
        &mut self,
        name: &str,
        ty: &IrType,
        size: u64,
        _generator: &mut IrGenerator,
    ) -> AllocationInfo {
        // In text-based IR, we just record the alloca instruction
        // The generator handles placing it in the entry block if needed
        let _ptr_name = format!("{}_ptr", name);

        // Note: Actual IR generation happens in the caller or via a specific instruction
        // Here we just return the info. The caller will add IrInstruction::Alloca

        self.stack_size_used += size;

        AllocationInfo {
            ptr: IrValue::LocalVar(name.to_string(), IrType::Pointer(Box::new(ty.clone()))),
            mode: self.mode,
            size,
            lifetime: Lifetime::Function,
            is_stack_allocated: true,
            name: name.to_string(),
        }
    }

    /// Allocate on the heap using malloc
    #[allow(dead_code)]
    fn allocate_heap(
        &mut self,
        name: &str,
        _ty: &IrType,
        size: u64,
        generator: &mut IrGenerator,
    ) -> AllocationInfo {
        let ptr_name = format!("{}_heap_ptr", name);

        // Register as a global
        generator.add_global(&ptr_name, IrType::Pointer(Box::new(IrType::I8)), None);

        AllocationInfo {
            ptr: IrValue::GlobalVar(ptr_name, IrType::Pointer(Box::new(IrType::I8))),
            mode: self.mode,
            size,
            lifetime: Lifetime::Manual,
            is_stack_allocated: false,
            name: name.to_string(),
        }
    }

    /// Helper to estimate type size in bytes
    #[allow(dead_code)]
    pub fn get_type_size(&self, ty: &IrType) -> u64 {
        match ty {
            IrType::I1 => 1,
            IrType::I8 => 1,
            IrType::I16 => 2,
            IrType::I32 => 4,
            IrType::I64 => 8,
            IrType::Float => 4,
            IrType::Double => 8,
            IrType::Pointer(_) => 8,
            IrType::Array(elem, len) => self.get_type_size(elem) * (*len as u64),
            IrType::Vector(elem, len) => self.get_type_size(elem) * (*len as u64),
            IrType::Struct(..) => 16, // Conservative estimate for named structs
            _ => 8,
        }
    }

    #[allow(dead_code)]
    pub fn reset_stack(&mut self) {
        self.stack_size_used = 0;
    }

    /// Allocate from Arena (Advanced Allocation)
    #[allow(dead_code)]
    fn allocate_from_arena(
        &mut self,
        name: &str,
        _ty: &IrType,
        size: u64,
        generator: &mut IrGenerator,
    ) -> AllocationInfo {
        // Create an arena pointer if it doesn't exist
        let arena_name = "global_arena_ptr";
        if !generator.globals.iter().any(|(n, _)| n == arena_name) {
            generator.add_global(arena_name, IrType::Pointer(Box::new(IrType::I8)), None);

            // Note: In a real system, we'd initialize this with malloc in a startup function
            // For now, this just registers the global
        }

        // Just like heap but using the global arena context
        // This is a simplified version of arena allocation suitable for text IR
        let ptr_name = format!("{}_arena_obj", name);
        generator.add_global(&ptr_name, IrType::Pointer(Box::new(IrType::I8)), None);

        AllocationInfo {
            ptr: IrValue::GlobalVar(ptr_name, IrType::Pointer(Box::new(IrType::I8))),
            mode: self.mode,
            size,
            lifetime: Lifetime::Block,
            is_stack_allocated: false,
            name: name.to_string(),
        }
    }

    /// Allocate from Memory Pool (Advanced Allocation)
    #[allow(dead_code)]
    fn allocate_from_pool(
        &mut self,
        name: &str,
        _ty: &IrType,
        size: u64,
        generator: &mut IrGenerator,
    ) -> AllocationInfo {
        let pool_name = format!("pool_{}_bytes", size);
        if !generator.globals.iter().any(|(n, _)| n == &pool_name) {
            generator.add_global(&pool_name, IrType::Pointer(Box::new(IrType::I8)), None);
        }

        let ptr_name = format!("{}_pool_obj", name);
        generator.add_global(&ptr_name, IrType::Pointer(Box::new(IrType::I8)), None);

        AllocationInfo {
            ptr: IrValue::GlobalVar(ptr_name, IrType::Pointer(Box::new(IrType::I8))),
            mode: self.mode,
            size,
            lifetime: Lifetime::Block,
            is_stack_allocated: false,
            name: name.to_string(),
        }
    }
}
