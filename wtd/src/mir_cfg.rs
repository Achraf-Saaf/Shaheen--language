use crate::mir::*;
use std::collections::{HashMap, HashSet, VecDeque};

/// CFG builder for MIR functions
#[derive(Debug, Clone)]
pub struct MirCfg {
    /// Basic block adjacency (predecessors, successors)
    pub preds: HashMap<BlockId, Vec<BlockId>>,
    pub succs: HashMap<BlockId, Vec<BlockId>>,
    /// Entry block
    pub entry: BlockId,
    /// Reachable blocks from entry
    pub reachable: HashSet<BlockId>,
    /// Immediate dominators: idom[b] = immediate dominator of b
    pub idom: HashMap<BlockId, BlockId>,
    /// Dominator tree children: dom_children[b] = blocks dominated by b
    pub dom_children: HashMap<BlockId, Vec<BlockId>>,
    /// Dominance frontier: df[b] = blocks where b's dominance stops
    pub dom_frontier: HashMap<BlockId, HashSet<BlockId>>,
    /// Natural loop bodies, unioned by header and sorted by header ID.
    pub loops: Vec<(BlockId, HashSet<BlockId>)>,
    /// Number of distinct natural-loop headers whose bodies contain each block
    pub loop_depth: HashMap<BlockId, usize>,
}

impl MirCfg {
    /// Build CFG from a MIR function
    pub fn build(mir: &MirFunction) -> Self {
        let entry = mir.entry;
        let num_blocks = mir.blocks.len();
        let block_ids: Vec<BlockId> = mir.blocks.iter().map(|b| b.id).collect();

        // 1. Compute successors
        let succs = Self::compute_successors(mir);

        // 2. Compute predecessors
        let mut preds: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
        for &b in &block_ids {
            preds.entry(b).or_default();
        }
        for (&from, to_list) in &succs {
            for &to in to_list {
                if to < num_blocks {
                    preds.entry(to).or_default().push(from);
                }
            }
        }

        // HashMap iteration order must not choose predecessor order or tree shape.
        for predecessors in preds.values_mut() {
            predecessors.sort_unstable();
        }

        // 3. Compute reachable blocks (BFS from entry)
        let reachable = Self::compute_reachable(entry, &succs, num_blocks);

        // 4. Compute dominators (iterative dataflow)
        let idom = Self::compute_idoms(entry, &block_ids, &preds, &succs, &reachable, num_blocks);

        // 5. Build dominator tree children
        let dom_children = Self::build_dom_tree(&idom, entry);

        // 6. Compute dominance frontier
        let dom_frontier = Self::compute_dom_frontier(&idom, &preds, &block_ids, &reachable);

        // 7. Detect natural loops
        let loops = Self::detect_loops(&succs, &preds, &idom, &reachable, num_blocks);

        // 8. Compute loop nesting depth
        let loop_depth = Self::compute_loop_depth(&loops, num_blocks);

        MirCfg {
            preds,
            succs,
            entry,
            reachable,
            idom,
            dom_children,
            dom_frontier,
            loops,
            loop_depth,
        }
    }

    /// Get successors of each block
    fn compute_successors(mir: &MirFunction) -> HashMap<BlockId, Vec<BlockId>> {
        let mut succs = HashMap::new();
        for block in &mir.blocks {
            let targets = terminator_targets(&block.terminator);
            succs.insert(block.id, targets);
        }
        succs
    }

    /// BFS reachable blocks from entry
    fn compute_reachable(
        entry: BlockId,
        succs: &HashMap<BlockId, Vec<BlockId>>,
        num_blocks: usize,
    ) -> HashSet<BlockId> {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        if entry < num_blocks {
            visited.insert(entry);
            queue.push_back(entry);
        }
        while let Some(b) = queue.pop_front() {
            if let Some(targets) = succs.get(&b) {
                for &t in targets {
                    if t < num_blocks && !visited.contains(&t) {
                        visited.insert(t);
                        queue.push_back(t);
                    }
                }
            }
        }
        visited
    }

    /// Cooper–Harvey–Waterman dominators, ordered by DFS reverse postorder.
    /// Block IDs are coordinates, not dominator ranks; entry need not be zero.
    fn compute_idoms(
        entry: BlockId,
        _block_ids: &[BlockId],
        preds: &HashMap<BlockId, Vec<BlockId>>,
        succs: &HashMap<BlockId, Vec<BlockId>>,
        reachable: &HashSet<BlockId>,
        _num_blocks: usize,
    ) -> HashMap<BlockId, BlockId> {
        if !reachable.contains(&entry) {
            return HashMap::new();
        }

        let mut post_order = Vec::new();
        let mut visited = HashSet::new();
        let mut stack = vec![(entry, false)];
        while let Some((block, processed)) = stack.pop() {
            if processed {
                post_order.push(block);
            } else if visited.insert(block) {
                stack.push((block, true));
                if let Some(targets) = succs.get(&block) {
                    for &target in targets.iter().rev() {
                        if reachable.contains(&target) && !visited.contains(&target) {
                            stack.push((target, false));
                        }
                    }
                }
            }
        }
        post_order.reverse();
        let rank: HashMap<BlockId, usize> = post_order
            .iter()
            .enumerate()
            .map(|(index, &block)| (block, index))
            .collect();
        let mut idom = HashMap::from([(entry, entry)]);

        let mut changed = true;
        while changed {
            changed = false;
            for &block in post_order.iter().skip(1) {
                let mut known_predecessors = preds
                    .get(&block)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|pred| reachable.contains(pred) && idom.contains_key(pred));
                let Some(mut parent) = known_predecessors.next() else {
                    continue;
                };
                for pred in known_predecessors {
                    parent = Self::intersect(pred, parent, &idom, &rank);
                }
                assert!(
                    rank[&parent] < rank[&block],
                    "MirCfg: immediate dominator must precede its child in reverse postorder"
                );
                if idom.get(&block) != Some(&parent) {
                    idom.insert(block, parent);
                    changed = true;
                }
            }
        }
        assert_eq!(
            idom.len(),
            reachable.len(),
            "MirCfg: incomplete dominator tree"
        );
        idom
    }

    fn intersect(
        mut a: BlockId,
        mut b: BlockId,
        idom: &HashMap<BlockId, BlockId>,
        rank: &HashMap<BlockId, usize>,
    ) -> BlockId {
        while a != b {
            while rank[&a] > rank[&b] {
                let parent = idom[&a];
                assert!(
                    rank[&parent] < rank[&a],
                    "MirCfg: non-progressing dominator chain"
                );
                a = parent;
            }
            while rank[&b] > rank[&a] {
                let parent = idom[&b];
                assert!(
                    rank[&parent] < rank[&b],
                    "MirCfg: non-progressing dominator chain"
                );
                b = parent;
            }
        }
        a
    }

    fn build_dom_tree(
        idom: &HashMap<BlockId, BlockId>,
        _entry: BlockId,
    ) -> HashMap<BlockId, Vec<BlockId>> {
        let mut children: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
        for (&child, &parent) in idom {
            if child == parent {
                continue;
            }
            children.entry(parent).or_default().push(child);
        }
        for siblings in children.values_mut() {
            siblings.sort_unstable();
        }
        children
    }

    fn compute_dom_frontier(
        idom: &HashMap<BlockId, BlockId>,
        preds: &HashMap<BlockId, Vec<BlockId>>,
        block_ids: &[BlockId],
        reachable: &HashSet<BlockId>,
    ) -> HashMap<BlockId, HashSet<BlockId>> {
        let mut df: HashMap<BlockId, HashSet<BlockId>> = HashMap::new();
        for &block in block_ids {
            if !reachable.contains(&block) {
                continue;
            }
            let parent = idom[&block];
            // Entry has no strict dominator. A backedge to it contributes to
            // its frontier even with only one predecessor, including itself.
            let stop = (parent != block).then_some(parent);
            for &pred in preds.get(&block).into_iter().flatten() {
                if !reachable.contains(&pred) {
                    continue;
                }
                let mut runner = pred;
                while Some(runner) != stop {
                    df.entry(runner).or_default().insert(block);
                    let next = idom[&runner];
                    if next == runner {
                        break;
                    }
                    runner = next;
                }
            }
        }
        df
    }

    /// Natural loops, unioned by header across all dominance backedges.
    /// Self-loops are natural loops; irreducible cycles without a dominating
    /// header are not relabelled as natural loops.
    fn detect_loops(
        succs: &HashMap<BlockId, Vec<BlockId>>,
        preds: &HashMap<BlockId, Vec<BlockId>>,
        idom: &HashMap<BlockId, BlockId>,
        reachable: &HashSet<BlockId>,
        num_blocks: usize,
    ) -> Vec<(BlockId, HashSet<BlockId>)> {
        let mut by_header: HashMap<BlockId, HashSet<BlockId>> = HashMap::new();
        for tail in 0..num_blocks {
            if !reachable.contains(&tail) {
                continue;
            }
            for &header in succs.get(&tail).into_iter().flatten() {
                if reachable.contains(&header) && Self::dominates(header, tail, idom) {
                    let body = by_header.entry(header).or_default();
                    body.insert(header);
                    Self::collect_loop_body(tail, preds, reachable, body);
                }
            }
        }
        let mut loops: Vec<_> = by_header.into_iter().collect();
        loops.sort_by_key(|(header, _)| *header);
        loops
    }

    fn dominates(a: BlockId, b: BlockId, idom: &HashMap<BlockId, BlockId>) -> bool {
        let mut cur = b;
        loop {
            if cur == a {
                return true;
            }
            if let Some(&parent) = idom.get(&cur) {
                if parent == cur {
                    return false;
                }
                cur = parent;
            } else {
                return false;
            }
        }
    }

    fn collect_loop_body(
        tail: BlockId,
        preds: &HashMap<BlockId, Vec<BlockId>>,
        reachable: &HashSet<BlockId>,
        body: &mut HashSet<BlockId>,
    ) {
        // The header is already in body, so traversal stops there. Walking
        // predecessors (not idom) retains every branch that can reach the tail.
        let mut stack = vec![tail];
        while let Some(block) = stack.pop() {
            if body.insert(block) {
                for &pred in preds.get(&block).into_iter().flatten() {
                    if reachable.contains(&pred) && !body.contains(&pred) {
                        stack.push(pred);
                    }
                }
            }
        }
    }

    /// Compute loop nesting depth per block
    fn compute_loop_depth(
        loops: &[(BlockId, HashSet<BlockId>)],
        num_blocks: usize,
    ) -> HashMap<BlockId, usize> {
        let mut depth: HashMap<BlockId, usize> = HashMap::new();
        for b in 0..num_blocks {
            let d = loops.iter().filter(|(_, body)| body.contains(&b)).count();
            depth.insert(b, d);
        }
        depth
    }

    /// Check if a block is in a loop
    pub fn is_in_loop(&self, block: BlockId) -> bool {
        self.loop_depth.get(&block).copied().unwrap_or(0) > 0
    }

    /// Return the unique inclusion-minimal natural loop containing the block.
    /// Overlapping incomparable minimal loops have no unique innermost header.
    pub fn innermost_loop(&self, block: BlockId) -> Option<BlockId> {
        let mut minimal = self.loops.iter().filter(|(_, body)| {
            body.contains(&block)
                && !self.loops.iter().any(|(_, other)| {
                    other.contains(&block) && other.len() < body.len() && other.is_subset(body)
                })
        });
        match (minimal.next(), minimal.next()) {
            (Some((header, _)), None) => Some(*header),
            _ => None,
        }
    }
}

/// Extract all block targets from a terminator
pub fn terminator_targets(term: &Terminator) -> Vec<BlockId> {
    match term {
        Terminator::Goto(t) => vec![*t],
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            let mut t: Vec<BlockId> = targets.iter().map(|(_, b)| *b).collect();
            t.push(*otherwise);
            t
        }
        Terminator::Call {
            destination,
            target,
            unwind,
            ..
        } => {
            let mut t = vec![*target, *unwind];
            if let Some((_, dest)) = destination {
                t.push(*dest);
            }
            t
        }
        Terminator::Return { .. } | Terminator::Unreachable => vec![],
        Terminator::DropAndContinue(_, next) => vec![*next],
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => vec![*catch_block, *cleanup_block],
        Terminator::TailCall { .. } => vec![],
        Terminator::Yield { resume, drop, .. } => {
            let mut t = vec![*resume];
            if let Some(d) = drop {
                t.push(*d);
            }
            t
        }
        Terminator::InlineAsm { target, unwind, .. } => {
            let mut t = vec![*target];
            if let Some(u) = unwind {
                t.push(*u);
            }
            t
        }
        Terminator::CoroutineDrop {
            continue_target,
            unwind_target,
        } => {
            let mut t = vec![*continue_target];
            if let Some(u) = unwind_target {
                t.push(*u);
            }
            t
        }
        Terminator::Break { target } | Terminator::Continue { target } => vec![*target],
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_func(blocks: Vec<BasicBlock>, entry: BlockId) -> MirFunction {
        MirFunction {
            escape_drop_sites: Default::default(),
            name: Some("test".into()),
            param_count: 0,
            locals: vec![],
            blocks,
            entry,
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
            method_origins: std::collections::HashMap::new(),
            struct_layouts: std::collections::HashMap::new(),
            pointer_params: Vec::new(),
        }
    }

    fn block(id: BlockId, term: Terminator) -> BasicBlock {
        BasicBlock {
            id,
            instructions: vec![],
            terminator: term,
        }
    }

    #[test]
    fn test_cfg_simple_linear() {
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(1, Terminator::Goto(2));
        let b2 = block(2, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2], 0);
        let cfg = MirCfg::build(&f);
        assert!(cfg.reachable.contains(&0));
        assert!(cfg.reachable.contains(&1));
        assert!(cfg.reachable.contains(&2));
        assert_eq!(cfg.succs[&0], vec![1]);
        assert_eq!(cfg.preds[&1], vec![0]);
    }

    #[test]
    fn test_dominators_simple() {
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(1, Terminator::Goto(2));
        let b2 = block(2, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2], 0);
        let cfg = MirCfg::build(&f);
        assert_eq!(cfg.idom.get(&0), Some(&0));
        assert_eq!(cfg.idom.get(&1), Some(&0));
        assert_eq!(cfg.idom.get(&2), Some(&1));
    }

    #[test]
    fn test_dominators_if_else() {
        // Entry → if_cond → then / else → merge → return
        let b0 = block(
            0,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 1)],
                otherwise: 2,
            },
        );
        let b1 = block(1, Terminator::Goto(3));
        let b2 = block(2, Terminator::Goto(3));
        let b3 = block(3, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3], 0);
        let cfg = MirCfg::build(&f);
        assert_eq!(cfg.idom.get(&0), Some(&0));
        assert_eq!(cfg.idom.get(&3), Some(&0));
        // b0 dominates b3
        assert!(MirCfg::dominates(0, 3, &cfg.idom));
    }

    #[test]
    fn test_loop_detection() {
        // Entry → header → body → header → exit → return
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2)],
                otherwise: 3,
            },
        );
        let b2 = block(2, Terminator::Goto(1));
        let b3 = block(3, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3], 0);
        let cfg = MirCfg::build(&f);

        // Should detect one loop with header = 1
        assert!(!cfg.loops.is_empty(), "should detect at least one loop");
        let has_loop = cfg
            .loops
            .iter()
            .any(|(h, body)| *h == 1 && body.contains(&2));
        assert!(
            has_loop,
            "loop should have header 1 with body containing block 2"
        );
    }

    #[test]
    fn test_loop_depth() {
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2)],
                otherwise: 3,
            },
        );
        let b2 = block(2, Terminator::Goto(1));
        let b3 = block(3, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3], 0);
        let cfg = MirCfg::build(&f);
        assert_eq!(cfg.loop_depth.get(&0), Some(&0));
        assert_eq!(cfg.loop_depth.get(&1), Some(&1));
        assert_eq!(cfg.loop_depth.get(&2), Some(&1));
        assert_eq!(cfg.loop_depth.get(&3), Some(&0));
    }

    #[test]
    fn test_is_in_loop() {
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2)],
                otherwise: 3,
            },
        );
        let b2 = block(2, Terminator::Goto(1));
        let b3 = block(3, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3], 0);
        let cfg = MirCfg::build(&f);
        assert!(!cfg.is_in_loop(0));
        assert!(cfg.is_in_loop(1));
        assert!(cfg.is_in_loop(2));
        assert!(!cfg.is_in_loop(3));
    }

    // Verification Test: Nested loops
    #[test]
    fn test_nested_loops_cfg() {
        // Outer loop: b0 -> b1 -> b2 -> b1 (backedge)
        // Inner loop inside b2: b2 -> b3 -> b4 -> b3
        // exit: b5
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2)],
                otherwise: 5,
            },
        );
        let b2 = block(
            2,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 3)],
                otherwise: 1,
            },
        );
        let b3 = block(
            3,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 4)],
                otherwise: 2,
            },
        );
        let b4 = block(4, Terminator::Goto(3));
        let b5 = block(5, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3, b4, b5], 0);
        let cfg = MirCfg::build(&f);

        // Should detect both loops
        assert!(
            cfg.loops.len() >= 2,
            "should detect nested loops, found {}",
            cfg.loops.len()
        );

        // Check nesting depth: outermost blocks in 0, innermost in 3,4
        assert_eq!(cfg.loop_depth.get(&0), Some(&0));
        assert_eq!(cfg.loop_depth.get(&2), Some(&2)); // in outer loop but not inner
        assert!(cfg.loop_depth.get(&3).copied().unwrap_or(0) >= 2);
    }

    // Verification Test: Break/Continue handling
    #[test]
    fn test_break_continue_cfg() {
        // Block 0: entry
        // Block 1: loop header (condition)
        // Block 2: loop body (has break -> exit)
        // Block 3: after break (exit)
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2)],
                otherwise: 3,
            },
        );
        let b2 = block(2, Terminator::Break { target: 3 });
        let b3 = block(3, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3], 0);
        let cfg = MirCfg::build(&f);

        // Entry dominates all
        assert!(MirCfg::dominates(0, 3, &cfg.idom));
    }

    // Verification Test: If inside While
    #[test]
    fn test_if_inside_while_cfg() {
        // Entry -> while_cond -> body_with_if -> while_cond/exit
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2)],
                otherwise: 4,
            },
        );
        let b2 = block(
            2,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 3)],
                otherwise: 0, // continue back to while header
            },
        );
        let b3 = block(3, Terminator::Goto(1)); // exit the loop
        let b4 = block(4, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3, b4], 0);
        let cfg = MirCfg::build(&f);

        // All blocks reachable
        assert!(cfg.reachable.contains(&0));
        assert!(cfg.reachable.contains(&1));
        assert!(cfg.reachable.contains(&2));

        // While header dominates loop body
        assert!(MirCfg::dominates(1, 2, &cfg.idom));
    }

    // Verification Test: Unreachable blocks detection
    #[test]
    fn test_unreachable_blocks_detected() {
        // Block 0 -> block 1 -> return
        // Block 2 is unreachable (dead code)
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(1, Terminator::Return { value: None });
        let b2 = block(2, Terminator::Return { value: None }); // unreachable
        let f = make_func(vec![b0, b1, b2], 0);
        let cfg = MirCfg::build(&f);

        // Block 2 should NOT be reachable
        assert!(!cfg.reachable.contains(&2), "block 2 should be unreachable");
        assert_eq!(cfg.reachable.len(), 2);
    }

    // Verification Test: Dominance frontier
    #[test]
    fn test_dominance_frontier() {
        // Two blocks merge into one - the merge point should be in frontier
        let b0 = block(
            0,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 1), (0, 2)],
                otherwise: 3,
            },
        );
        let b1 = block(1, Terminator::Goto(3));
        let b2 = block(2, Terminator::Goto(3));
        let b3 = block(3, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3], 0);
        let cfg = MirCfg::build(&f);

        // b0 should be in the dominance frontier of at least one block
        // because both b1 and b2 jump to b3
        let has_frontier = cfg.dom_frontier.values().any(|set| set.contains(&3));
        assert!(
            has_frontier,
            "dominance frontier should contain merge block 3"
        );
    }

    // Verification Test: Complex CFG with multiple branches
    #[test]
    fn test_complex_cfg_multiple_branches() {
        // Diamond pattern: entry -> left, right -> merge
        let b0 = block(0, Terminator::Goto(1));
        let b1 = block(
            1,
            Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, 2), (0, 3)],
                otherwise: 4,
            },
        );
        let b2 = block(2, Terminator::Goto(4));
        let b3 = block(3, Terminator::Goto(4));
        let b4 = block(4, Terminator::Return { value: None });
        let f = make_func(vec![b0, b1, b2, b3, b4], 0);
        let cfg = MirCfg::build(&f);

        assert_eq!(cfg.reachable.len(), 5);
        assert_eq!(cfg.succs[&1].len(), 3); // multiple successors
        assert_eq!(cfg.preds[&4].len(), 3); // merge from b1 (otherwise), b2, b3
    }
}
