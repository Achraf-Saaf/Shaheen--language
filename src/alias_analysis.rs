use crate::mir::*;
use std::collections::{HashMap, HashSet};

/// A simple but real alias analysis for MIR.
///
/// Classification per local:
/// - **NoAlias**: local is never borrowed (safe to optimize)
/// - **MayAlias**: local may be borrowed (conservative)
/// - **MustAlias**: two locals always point to the same memory
///
/// We track:
/// 1. Direct borrows: `r = &x` → `r` aliases `x`
/// 2. Mutable borrows: `r = &mut x` → `r` uniquely aliases `x`
/// 3. Derived borrows: field access of a borrowed place
///
/// This is a flow-insensitive, intraprocedural analysis — good enough
/// for most optimizations while being cheap to compute.
#[derive(Debug, Clone)]
pub struct AliasResult {
    /// For each local, which other locals it may alias
    pub alias_sets: HashMap<LocalId, HashSet<LocalId>>,
    /// Locals that may have been mutated through a mutable borrow
    pub mutated_through_borrow: HashSet<LocalId>,
    /// Locals that are known to be unaliased (safe for stack allocation)
    pub unaliased: HashSet<LocalId>,
}

/// Run alias analysis on a MIR function
pub fn analyze_alias(mir: &MirFunction) -> AliasResult {
    let mut alias_sets: HashMap<LocalId, HashSet<LocalId>> = HashMap::new();
    let mut mutated_through_borrow = HashSet::new();

    // Phase 1: collect all borrows
    let mut borrow_edges: Vec<(LocalId, LocalId, bool)> = Vec::new(); // (borrower, target, is_mut)

    for block in &mir.blocks {
        for instr in &block.instructions {
            match instr {
                Instruction::Assign(place, Rvalue::Borrow(_, kind, target)) => {
                    let borrower = place.local();
                    let target_local = target.local();
                    let is_mut = matches!(kind, BorrowKind::Mutable);
                    borrow_edges.push((borrower, target_local, is_mut));
                }
                Instruction::Assign(place, Rvalue::Dereference(_, src)) => {
                    let dest = place.local();
                    let src_local = src.local();
                    // *src → dest: dest may alias what src points to
                    // We conservatively say dest aliases src
                    alias_sets.entry(dest).or_default().insert(src_local);
                    alias_sets.entry(src_local).or_default().insert(dest);
                }
                _ => {}
            }
        }
    }

    // Phase 2: propagate alias relations transitively
    for (borrower, target, is_mut) in &borrow_edges {
        alias_sets.entry(*borrower).or_default().insert(*target);
        alias_sets.entry(*target).or_default().insert(*borrower);
        if *is_mut {
            mutated_through_borrow.insert(*target);
        }
    }

    // Phase 3: compute transitive closure (simplified — one hop is enough for most cases)
    let mut changed = true;
    while changed {
        changed = false;
        let keys: Vec<LocalId> = alias_sets.keys().copied().collect();
        for k in &keys {
            let neighbors: Vec<LocalId> = alias_sets
                .get(k)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default();
            for n in neighbors {
                if let Some(n_set) = alias_sets.get(&n).cloned() {
                    if let Some(k_set) = alias_sets.get_mut(k) {
                        for n2 in n_set {
                            if k_set.insert(n2) {
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
    }

    // Phase 4: determine unaliased locals (locals not involved in any borrow)
    let all_aliased: HashSet<LocalId> = alias_sets
        .keys()
        .copied()
        .chain(alias_sets.values().flat_map(|s| s.iter().copied()))
        .collect();

    let mut unaliased = HashSet::new();
    for i in 0..mir.locals.len() {
        if !all_aliased.contains(&i) {
            unaliased.insert(i);
        }
    }

    AliasResult {
        alias_sets,
        mutated_through_borrow,
        unaliased,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_aliasing() {
        let mut mir = MirFunction {
            escape_drop_sites: Default::default(),
            name: Some("test".to_string()),
            param_count: 0,
            locals: vec![
                LocalDecl {
                    ty: TypeId(0),
                    mutability: Mutability::Mutable,
                    name: Some("x".into()),
                },
                LocalDecl {
                    ty: TypeId(0),
                    mutability: Mutability::Mutable,
                    name: Some("y".into()),
                },
            ],
            blocks: vec![BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
                )],
                terminator: Terminator::Return { value: None },
            }],
            entry: 0,
            return_block: None,
            borrows: vec![],
            move_records: vec![],
            drop_records: vec![],
            deref_store_facts: vec![],
            element_store_facts: vec![],
            element2d_store_facts: vec![],
            element2d_read_facts: vec![],
            projected_field_store_facts: vec![],
            returns_struct: false,
            return_type: None,
            is_entry: false,
            entry_priority: 0,
            opaque_types: vec![],
            promoted: vec![],
            coroutine_info: None,
            typed_locals_count: 0,
            borrow_source: vec![],
            method_origins: HashMap::new(),
            struct_layouts: HashMap::new(),
            pointer_params: Vec::new(),
        };

        let result = analyze_alias(&mut mir);
        assert!(result.unaliased.contains(&0), "local 0 should be unaliased");
        assert!(result.unaliased.contains(&1), "local 1 should be unaliased");
    }

    #[test]
    fn test_simple_borrow() {
        let mut mir = MirFunction {
            escape_drop_sites: Default::default(),
            name: Some("test".to_string()),
            param_count: 0,
            locals: vec![
                LocalDecl {
                    ty: TypeId(0),
                    mutability: Mutability::Mutable,
                    name: Some("x".into()),
                },
                LocalDecl {
                    ty: TypeId(1),
                    mutability: Mutability::Mutable,
                    name: Some("r".into()),
                },
            ],
            blocks: vec![BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
                    ),
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(0)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            }],
            entry: 0,
            return_block: None,
            borrows: vec![],
            move_records: vec![],
            drop_records: vec![],
            deref_store_facts: vec![],
            element_store_facts: vec![],
            element2d_store_facts: vec![],
            element2d_read_facts: vec![],
            projected_field_store_facts: vec![],
            returns_struct: false,
            return_type: None,
            is_entry: false,
            entry_priority: 0,
            opaque_types: vec![],
            promoted: vec![],
            coroutine_info: None,
            typed_locals_count: 0,
            borrow_source: vec![],
            method_origins: HashMap::new(),
            struct_layouts: HashMap::new(),
            pointer_params: Vec::new(),
        };

        let result = analyze_alias(&mut mir);
        // local 1 (r) should alias local 0 (x)
        assert!(
            result.alias_sets.get(&1).map_or(false, |s| s.contains(&0)),
            "r should alias x"
        );
        // local 0 should not be unaliased (it's borrowed)
        assert!(
            !result.unaliased.contains(&0),
            "borrowed local should not be unaliased"
        );
    }
}
