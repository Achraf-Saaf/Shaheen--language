use crate::mir::{BlockId, Instruction, MirFunction, Place, Rvalue};
use crate::mir_cfg::MirCfg;
use std::collections::{HashMap, HashSet};

/// Identifies a unique memory version
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemoryVersion(pub usize);

/// Identifies a Memory SSA Node
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemoryNodeId(pub usize);

/// Represents a node in the Memory SSA graph
#[derive(Debug, Clone)]
pub enum MemoryNode {
    /// MemoryDef(id, previous_version, place, new_version)
    /// A definition creates a new memory version
    Def {
        id: MemoryNodeId,
        prev_version: MemoryVersion,
        place: Place,
        new_version: MemoryVersion,
        location: (BlockId, usize),
    },
    /// MemoryUse(id, version, place)
    /// A use reads from a specific memory version
    Use {
        id: MemoryNodeId,
        version: MemoryVersion,
        place: Place,
        location: (BlockId, usize),
    },
    /// MemoryPhi(id, versions, block, new_version)
    /// A phi merges multiple memory versions at a CFG join point
    Phi {
        id: MemoryNodeId,
        block: BlockId,
        incoming: Vec<(BlockId, MemoryVersion)>,
        new_version: MemoryVersion,
        /// The live-on-entry initial version, present ONLY when this phi's
        /// block is the CFG entry. The entry has a virtual start-path
        /// predecessor that `incoming` (filled from real CFG edges during
        /// renaming) cannot name; without it an entry phi silently drops
        /// the function's initial memory (#24). No fake BlockId is minted.
        live_on_entry: Option<MemoryVersion>,
    },
}

/// The Memory SSA structure for a MIR function
#[derive(Debug, Clone)]
pub struct MemorySsa {
    pub nodes: HashMap<MemoryNodeId, MemoryNode>,
    /// Maps a block to its MemoryPhi (if it has one)
    pub block_phis: HashMap<BlockId, MemoryNodeId>,
    /// Maps a specific instruction (block, statement_index) to its MemoryDefs
    pub defs_at: HashMap<(BlockId, usize), Vec<MemoryNodeId>>,
    /// Maps a specific instruction (block, statement_index) to its MemoryUses
    pub uses_at: HashMap<(BlockId, usize), Vec<MemoryNodeId>>,

    next_node_id: usize,
    next_version: usize,
}

impl MemorySsa {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            block_phis: HashMap::new(),
            defs_at: HashMap::new(),
            uses_at: HashMap::new(),
            next_node_id: 0,
            next_version: 0,
        }
    }

    fn fresh_node_id(&mut self) -> MemoryNodeId {
        let id = self.next_node_id;
        self.next_node_id += 1;
        MemoryNodeId(id)
    }

    fn fresh_version(&mut self) -> MemoryVersion {
        let ver = self.next_version;
        self.next_version += 1;
        MemoryVersion(ver)
    }

    /// Build Memory SSA for a given MIR function
    pub fn build(mir: &MirFunction, cfg: &MirCfg) -> Self {
        let mut mssa = Self::new();
        let initial_version = mssa.fresh_version();

        // Step 1: Insert Phi nodes at dominance frontiers for blocks with multiple predecessors
        let mut def_blocks = HashSet::new();
        for block in &mir.blocks {
            for instr in &block.instructions {
                if is_memory_write(instr) {
                    def_blocks.insert(block.id);
                }
            }
        }

        // Iterated dominance frontier to place phis
        let mut worklist: Vec<BlockId> = def_blocks.into_iter().collect();
        let mut has_phi = HashSet::new();

        while let Some(b) = worklist.pop() {
            if let Some(df) = cfg.dom_frontier.get(&b) {
                for &frontier_block in df {
                    if has_phi.insert(frontier_block) {
                        let phi_id = mssa.fresh_node_id();
                        let new_ver = mssa.fresh_version();
                        let phi = MemoryNode::Phi {
                            id: phi_id,
                            block: frontier_block,
                            incoming: Vec::new(), // To be filled in renaming phase
                            new_version: new_ver,
                            live_on_entry: (frontier_block == cfg.entry)
                                .then_some(initial_version),
                        };
                        mssa.nodes.insert(phi_id, phi);
                        mssa.block_phis.insert(frontier_block, phi_id);
                        worklist.push(frontier_block);
                    }
                }
            }
        }

        // Step 2: Rename variables to use versions
        // Since we are creating a generic Memory SSA, we model memory as a single monolithic array for simplicity first.
        // A better approach (future work) is to do it per-variable or per-alias-set.
        let mut current_version = HashMap::new();
        mssa.rename(cfg.entry, initial_version, &mut current_version, mir, cfg);

        mssa
    }

    fn rename(
        &mut self,
        block_id: BlockId,
        incoming_version: MemoryVersion,
        current_versions: &mut HashMap<BlockId, MemoryVersion>,
        mir: &MirFunction,
        cfg: &MirCfg,
    ) {
        let mut curr_ver = incoming_version;

        // Process phi in this block
        if let Some(&phi_id) = self.block_phis.get(&block_id) {
            if let Some(MemoryNode::Phi { new_version, .. }) = self.nodes.get(&phi_id) {
                curr_ver = *new_version;
            }
        }

        // Process instructions
        if let Some(block) = mir.blocks.iter().find(|b| b.id == block_id) {
            for (idx, instr) in block.instructions.iter().enumerate() {
                let loc = (block_id, idx);

                if is_memory_read(instr) {
                    let use_id = self.fresh_node_id();
                    let mem_use = MemoryNode::Use {
                        id: use_id,
                        version: curr_ver,
                        place: extract_read_place(instr),
                        location: loc,
                    };
                    self.nodes.insert(use_id, mem_use);
                    self.uses_at.entry(loc).or_default().push(use_id);
                }

                if is_memory_write(instr) {
                    let def_id = self.fresh_node_id();
                    let next_ver = self.fresh_version();
                    let mem_def = MemoryNode::Def {
                        id: def_id,
                        prev_version: curr_ver,
                        new_version: next_ver,
                        place: extract_write_place(instr),
                        location: loc,
                    };
                    self.nodes.insert(def_id, mem_def);
                    self.defs_at.entry(loc).or_default().push(def_id);
                    curr_ver = next_ver;
                }
            }
        }

        current_versions.insert(block_id, curr_ver);

        // Fill in phi parameters for successors
        if let Some(succs) = cfg.succs.get(&block_id) {
            for &succ in succs {
                if let Some(&phi_id) = self.block_phis.get(&succ) {
                    if let Some(MemoryNode::Phi { incoming, .. }) = self.nodes.get_mut(&phi_id) {
                        incoming.push((block_id, curr_ver));
                    }
                }
            }
        }

        // Recursively rename in dominator children
        if let Some(children) = cfg.dom_children.get(&block_id) {
            for &child in children {
                self.rename(child, curr_ver, current_versions, mir, cfg);
            }
        }
    }
}

fn is_memory_write(instr: &Instruction) -> bool {
    match instr {
        Instruction::Assign(..) => true,
        _ => false,
    }
}

fn is_memory_read(instr: &Instruction) -> bool {
    match instr {
        Instruction::Assign(_, Rvalue::Use(_, ..))
        | Instruction::Assign(_, Rvalue::Dereference(_, ..))
        | Instruction::Assign(_, Rvalue::FieldAccess { result_ty: _, .. })
        | Instruction::Assign(_, Rvalue::BinaryOp(_, ..))
        | Instruction::Assign(_, Rvalue::UnaryOp(_, ..)) => true,
        _ => false,
    }
}

fn extract_write_place(instr: &Instruction) -> Place {
    match instr {
        Instruction::Assign(p, _) => p.clone(),
        _ => Place::local_only(0), // Dummy fallback
    }
}

fn extract_read_place(instr: &Instruction) -> Place {
    match instr {
        Instruction::Assign(_, Rvalue::Use(_, crate::mir::Operand::Copy(_, p)))
        | Instruction::Assign(_, Rvalue::Use(_, crate::mir::Operand::Move(_, p)))
        | Instruction::Assign(_, Rvalue::Dereference(_, p)) => p.clone(),
        _ => Place::local_only(0), // Dummy fallback
    }
}
