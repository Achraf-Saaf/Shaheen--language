//! # MoveOut Tracking — تتبع عمليات النقل بمواقعها
//!
//! مبني على Rust's `rustc_mir_dataflow::move_paths`
//!
//! بدلاً من تتبع المتغيرات المنقولة كمجموعة، نتتبع كل عملية نقل
//! في موقعها المحدد. هذا ضروري لـ:
//! - `MaybeInitializedPlaces` — أي أماكن قد تكون مُهيئة
//! - `MaybeUninitializedPlaces` — أي أماكن قد تكون غير مُهيئة
//! - Drop Elaboration — معرفة ما يجب إسقاطه

use crate::mir::{Instruction, Location, MirFunction, Place, Rvalue};
use std::collections::{HashMap, HashSet};

/// معرّف مسار النقل
pub type MovePathIndex = usize;

/// معرّف عملية النقل
pub type MoveOutIndex = usize;

/// مسار نقل — تماثل Rust's MovePath
/// يمثل مكاناً يمكن نقله (متغير أو حقل)
#[derive(Debug, Clone)]
pub struct MovePath {
    /// المكان الذي يمثله هذا المسار
    pub place: Place,
    /// المسار الأب (للحقول)
    pub parent: Option<MovePathIndex>,
    /// المسارات الفرعية (حقول، عناصر)
    pub children: Vec<MovePathIndex>,
    /// هل تم نقل هذا المسار؟
    pub is_moved: bool,
}

/// عملية نقل واحدة — تماثل Rust's MoveOut
#[derive(Debug, Clone)]
pub struct MoveOut {
    /// المسار الذي تم نقله
    pub path: MovePathIndex,
    /// الموقع الذي تم فيه النقل
    pub location: Location,
}

/// تهيئة — تماثل Rust's Init
#[derive(Debug, Clone)]
pub struct Init {
    /// المسار الذي تم تهيئته
    pub path: MovePathIndex,
    /// الموقع الذي تم فيه التهيئة
    pub location: Location,
    /// هل هذه إعادة تهيئة؟
    pub is_reinit: bool,
    /// نوع التهيئة — يطابق Rust's InitKind
    pub kind: InitKind,
}

/// نوع التهيئة — يطابق Rust's InitKind
/// يتحكم في كيفية تفاعل التهيئة مع الحذف والنقل
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitKind {
    /// تهيئة عميقة: تهيئ المكان وجميع حقوله الفرعية
    /// مثال: `x = Foo { a: 1, b: 2 }` — يهيئ `x` و `x.a` و `x.b`
    Deep,
    /// تهيئة ضحلة: تهيئ المكان فقط بدون الحقول الفرعية
    /// مثال: `x.a = 1` — يهيئ `x.a` فقط
    Shallow,
    /// تهيئة لا تُبطلها panics: التهيئة تحدث فقط إذا لم يحدث panic
    /// مثال: `x = may_panic()` — إذا حدث panic، لم يتم التهيئة
    NonPanicPathOnly,
}

/// بيانات النقل — تماثل Rust's MoveData
/// تجمع كل المسارات وعمليات النقل والتهيئة
pub struct MoveData {
    /// جميع المسارات
    paths: Vec<MovePath>,
    /// خريطة المكان → مسار
    place_to_path: HashMap<Place, MovePathIndex>,
    /// عمليات النقل
    move_outs: Vec<MoveOut>,
    /// التهيئة
    inits: Vec<Init>,
    /// خريطة الموقع → نقل
    location_to_moves: HashMap<Location, Vec<MoveOutIndex>>,
    /// خريطة المسار → نقل
    path_to_moves: HashMap<MovePathIndex, Vec<MoveOutIndex>>,
    /// خريطة الموقع → تهيئة
    location_to_inits: HashMap<Location, Vec<usize>>,
}

impl MoveData {
    pub fn new() -> Self {
        Self {
            paths: Vec::new(),
            place_to_path: HashMap::new(),
            move_outs: Vec::new(),
            inits: Vec::new(),
            location_to_moves: HashMap::new(),
            path_to_moves: HashMap::new(),
            location_to_inits: HashMap::new(),
        }
    }

    /// بناء بيانات النقل من MIR
    pub fn build_from_mir(mir: &MirFunction) -> Self {
        let mut data = Self::new();

        for (block_idx, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block_idx,
                    statement: stmt_idx,
                };

                match instr {
                    Instruction::Assign(place, rvalue) => {
                        // التهيئة: مكان اليسار
                        let path = data.get_or_create_path(place.clone());
                        let init_idx = data.inits.len();
                        data.inits.push(Init {
                            path,
                            location,
                            is_reinit: data.paths.get(path).map_or(false, |p| p.is_moved),
                            kind: InitKind::Deep,
                        });
                        data.location_to_inits
                            .entry(location)
                            .or_default()
                            .push(init_idx);

                        // إذا المسار مُنقل، أعد تهيئته
                        if let Some(p) = data.paths.get_mut(path) {
                            p.is_moved = false;
                        }

                        // النقل: إذا Rvalue يحتوي على Move
                        match rvalue {
                            Rvalue::Use(_, crate::mir::Operand::Move(_, moved_place)) => {
                                data.record_move(moved_place.clone(), location);
                            }
                            Rvalue::FieldAccess {
                                result_ty: _,
                                object,
                                ..
                            } => {
                                // If the object is moved, it's a partial field move
                                if let crate::mir::Operand::Move(_, object_place) = object {
                                    data.record_move(object_place.clone(), location);
                                }
                            }
                            Rvalue::StructConstruct {
                                result_ty: _,
                                fields,
                                ..
                            } => {
                                // For struct construction, track any moved operands
                                for (_, op) in fields {
                                    if let crate::mir::Operand::Move(_, moved_place) = op {
                                        data.record_move(moved_place.clone(), location);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    Instruction::Drop(place, _) => {
                        let path = data.get_or_create_path(place.clone());
                        let move_idx = data.move_outs.len();
                        data.move_outs.push(MoveOut { path, location });
                        data.location_to_moves
                            .entry(location)
                            .or_default()
                            .push(move_idx);
                        data.path_to_moves.entry(path).or_default().push(move_idx);

                        if let Some(p) = data.paths.get_mut(path) {
                            p.is_moved = true;
                        }
                    }
                    Instruction::StorageDead(local) => {
                        // AO-DROP-SCHEDULE-FIX-01 (S1): `StorageDead` is a
                        // storage-liveness marker, NOT a move. It ends the
                        // validity of the local's storage from this point on,
                        // but it must not mark the value as moved.
                        //
                        // Previously this arm set `is_moved = true`, which made
                        // `drop_elaboration` prune a *required* `Drop` that
                        // precedes the `StorageDead` (or lives on a cleanup
                        // block). Keep the path registered so `find_path` still
                        // resolves the local, but leave `is_moved` untouched.
                        let place = crate::mir::Place::local_only(*local);
                        let _ = data.get_or_create_path(place);
                    }
                    _ => {}
                }
            }
        }

        data
    }

    /// تسجيل نقل (move-out) في موقع معين
    fn record_move(&mut self, place: Place, location: Location) {
        let moved_path = self.get_or_create_path(place.clone());
        let move_idx = self.move_outs.len();
        self.move_outs.push(MoveOut {
            path: moved_path,
            location,
        });
        self.location_to_moves
            .entry(location)
            .or_default()
            .push(move_idx);
        self.path_to_moves
            .entry(moved_path)
            .or_default()
            .push(move_idx);

        if let Some(p) = self.paths.get_mut(moved_path) {
            p.is_moved = true;
        }
    }

    /// الحصول على مسار أو إنشاؤه
    pub fn get_or_create_path(&mut self, place: Place) -> MovePathIndex {
        if let Some(&idx) = self.place_to_path.get(&place) {
            return idx;
        }

        let idx = self.paths.len();

        // إنشاء مسار الأب إذا لزم الأمر
        let parent = match &place {
            Place::Local { projection, .. } if projection.is_empty() => None,
            Place::Local {
                local, projection, ..
            } => {
                // إنشاء مسار للقاعدة (بدون آخر إسقاط)
                if !projection.is_empty() {
                    let parent_projection = projection[..projection.len() - 1].to_vec();
                    let parent_place = Place::Local {
                        local: *local,
                        projection: parent_projection,
                    };
                    let parent_idx = self.get_or_create_path(parent_place);
                    if let Some(parent_path) = self.paths.get_mut(parent_idx) {
                        parent_path.children.push(idx);
                    }
                    Some(parent_idx)
                } else {
                    None
                }
            }
        };

        self.paths.push(MovePath {
            place: place.clone(),
            parent,
            children: Vec::new(),
            is_moved: false,
        });
        self.place_to_path.insert(place, idx);

        idx
    }

    /// الحصول على مسار حسب المكان
    pub fn find_path(&self, place: &Place) -> Option<MovePathIndex> {
        self.place_to_path.get(place).copied()
    }

    /// الحصول على مسار
    pub fn get_path(&self, idx: MovePathIndex) -> Option<&MovePath> {
        self.paths.get(idx)
    }

    /// عمليات النقل في موقع
    pub fn moves_at(&self, location: &Location) -> Vec<&MoveOut> {
        self.location_to_moves
            .get(location)
            .map_or(&[] as &[usize], |v| v.as_slice())
            .iter()
            .filter_map(|idx| self.move_outs.get(*idx))
            .collect()
    }

    /// تهيئة في موقع
    pub fn inits_at(&self, location: &Location) -> Vec<&Init> {
        self.location_to_inits
            .get(location)
            .map_or(&[] as &[usize], |v| v.as_slice())
            .iter()
            .filter_map(|idx| self.inits.get(*idx))
            .collect()
    }

    /// هل المسار مُنقل؟
    pub fn is_moved(&self, path: MovePathIndex) -> bool {
        self.paths.get(path).map_or(false, |p| p.is_moved)
    }

    /// هل المسار أو أحد أبنائه مُنقل؟
    pub fn is_moved_or_child_moved(&self, path: MovePathIndex) -> bool {
        if self.is_moved(path) {
            return true;
        }

        if let Some(p) = self.paths.get(path) {
            for &child in &p.children {
                if self.is_moved_or_child_moved(child) {
                    return true;
                }
            }
        }

        false
    }

    /// هل أي ancestor (أب، جد، ...) مُنقل؟
    /// هذا يكتشف النقل الهرمي: نقل الأب ينقل جميع الأبناء
    pub fn is_ancestor_moved(&self, path: MovePathIndex) -> bool {
        let mut current = self.paths.get(path).and_then(|p| p.parent);
        while let Some(parent_idx) = current {
            if self.is_moved(parent_idx) {
                return true;
            }
            current = self.paths.get(parent_idx).and_then(|p| p.parent);
        }
        false
    }

    /// هل المسار فعلياً مُنقل (مباشرة أو عبر ancestor)؟
    /// يطابق راست: مكان مُنقل إذا تم نقله مباشرة أو تم نقل أحد أسلافه
    pub fn is_effectively_moved(&self, path: MovePathIndex) -> bool {
        self.is_moved(path) || self.is_ancestor_moved(path)
    }

    /// هل جميع أبناء المسار مُنقلون؟
    /// مفيد لتحديد ما إذا كان النقل الجزئي قد اكتمل
    pub fn all_children_moved(&self, path: MovePathIndex) -> bool {
        if let Some(p) = self.paths.get(path) {
            if p.children.is_empty() {
                return true; // لا أبناء = جميعهم مُنقلون
            }
            p.children.iter().all(|&child| self.is_moved(child))
        } else {
            false
        }
    }

    /// تحديد المسار كمُنقل مع نشر التأثير إلى الأبناء (نسخة hirarchical)
    /// يطابق راست: نقل الأب ينقل جميع الأبناء تلقائياً
    pub fn move_path_hierarchical(&mut self, path: MovePathIndex) {
        // تحديد هذا المسار فقط كمُنقل — الأبناء سيكونون "منقولين بشكل فعّال"
        // عبر is_effectively_moved التي تصعد إلى الأجداد
        if let Some(p) = self.paths.get_mut(path) {
            p.is_moved = true;
        }
    }

    /// إعادة تهيئة المسار مع إعادة التهيئة لأبناءه
    /// يطابق راست: تهيئة الأب تُهيئ جميع الأبناء
    pub fn init_path_hierarchical(&mut self, path: MovePathIndex) {
        if let Some(p) = self.paths.get_mut(path) {
            p.is_moved = false;
        }
        let children: Vec<MovePathIndex> = self
            .paths
            .get(path)
            .map(|p| p.children.clone())
            .unwrap_or_default();
        for child in children {
            self.init_path_hierarchical(child);
        }
    }

    /// تطبيق تأثير النقل على مسار وجميع أبنائه
    pub fn for_each_child<F: FnMut(MovePathIndex)>(&self, path: MovePathIndex, mut f: F) {
        f(path);
        if let Some(p) = self.paths.get(path) {
            for &child in &p.children {
                self.for_each_child(child, &mut f);
            }
        }
    }

    /// عدد المسارات
    pub fn num_paths(&self) -> usize {
        self.paths.len()
    }

    /// عدد عمليات النقل
    pub fn num_moves(&self) -> usize {
        self.move_outs.len()
    }

    /// عدد التهيئة
    pub fn num_inits(&self) -> usize {
        self.inits.len()
    }
}

/// Places المحتملة عدم تهيئتها — تماثل Rust's MaybeUninitializedPlaces
#[derive(Debug, Clone)]
pub struct MaybeUninitializedPlaces {
    /// المسارات التي قد تكون غير مُهيئة
    uninit: HashSet<MovePathIndex>,
}

impl MaybeUninitializedPlaces {
    pub fn compute(_mir: &MirFunction, move_data: &MoveData) -> Self {
        let mut uninit = HashSet::new();

        // جميع المسارات غير مُهيئة في البداية
        for idx in 0..move_data.num_paths() {
            // باستثناء المعاملات (المُهيئة عند الدخول)
            uninit.insert(idx);
        }

        // إزالة التهيئة
        for init in &move_data.inits {
            uninit.remove(&init.path);
        }

        // إضافة النقل
        for mov in &move_data.move_outs {
            uninit.insert(mov.path);
        }

        Self { uninit }
    }

    /// هل المسار غير مُهيّأ؟
    pub fn is_uninit(&self, path: MovePathIndex) -> bool {
        self.uninit.contains(&path)
    }
}

// ============================================================================
// DenseLocationMap — خريطة كل نقطة MIR إلى مؤشر كثيف
// يطابق Rust's DenseLocationMap — يسمح بتتبع البياناتي في كل نقطة بدقة
// ============================================================================

/// خريطة كثيفة: كل نقطة MIR تُعطى مؤشراً فريداً
/// هذا يسمح بتحليل بياناتي لكل نقطة (وليس فقط على مستوى الكتلة)
///
/// في راست: تحليل dataflow يتتبع الحالة عند كل Location (block, statement)
/// DenseLocationMap يحول هذا إلى مؤشر خطي: point_index = block_offset + stmt_idx
#[derive(Debug, Clone)]
pub struct DenseLocationMap {
    /// إزاحة كل كتلة في المؤشر الخطي
    block_offsets: Vec<usize>,
    /// العدد الكلي للنقاط
    total_points: usize,
}

impl DenseLocationMap {
    /// بناء خريطة كثيفة من MIR
    pub fn new(mir: &MirFunction) -> Self {
        let mut block_offsets = Vec::with_capacity(mir.blocks.len());
        let mut offset = 0;
        for block in &mir.blocks {
            block_offsets.push(offset);
            // كل كتلة لها (instructions.len() + 1) نقاط: واحدة لكل instruction + واحدة للterminator
            offset += block.instructions.len() + 1;
        }

        Self {
            block_offsets,
            total_points: offset,
        }
    }

    /// تحويل Location إلى مؤشر خطي
    pub fn point_index(&self, location: &Location) -> usize {
        self.block_offsets[location.block] + location.statement
    }

    /// تحويل مؤشر خطي إلى Location
    pub fn location_at(&self, index: usize) -> Location {
        // Binary search for the block
        let block = self
            .block_offsets
            .iter()
            .rposition(|&offset| offset <= index)
            .unwrap_or(0);
        Location {
            block,
            statement: index - self.block_offsets[block],
        }
    }

    /// عدد الكتل
    pub fn num_blocks(&self) -> usize {
        self.block_offsets.len()
    }

    /// عدد النقاط الكلي
    pub fn num_points(&self) -> usize {
        self.total_points
    }

    /// هل الموقع صالح؟
    pub fn is_valid_location(&self, location: &Location) -> bool {
        location.block < self.block_offsets.len()
    }
}

/// حالة بياناتي لكل نقطة — تُخزن BitField لكل متغير
/// يطابق Rust's BitSet-style dataflow state
#[derive(Debug, Clone, Default)]
pub struct PerPointDataflowState {
    /// الحالة لكل نقطة: point_index → set of items
    states: Vec<HashSet<usize>>,
}

impl PerPointDataflowState {
    pub fn new(num_points: usize) -> Self {
        Self {
            states: vec![HashSet::new(); num_points],
        }
    }

    /// تعيين حالة لنقطة
    pub fn get_state(&self, point: usize) -> &HashSet<usize> {
        &self.states[point]
    }

    /// تعيين حالة لنقطة (mutable)
    pub fn get_state_mut(&mut self, point: usize) -> &mut HashSet<usize> {
        &mut self.states[point]
    }

    /// إضافة عنصر لنقطة
    pub fn insert(&mut self, point: usize, item: usize) -> bool {
        self.states[point].insert(item)
    }

    /// هل النقطة تحتوي على عنصر؟
    pub fn contains(&self, point: usize, item: usize) -> bool {
        self.states[point].contains(&item)
    }

    /// دمج حالة من نقطة إلى أخرى
    pub fn merge_from(&mut self, target: usize, source: usize) -> bool {
        let mut changed = false;
        let source_items: Vec<usize> = self.states[source].iter().copied().collect();
        for item in source_items {
            if self.states[target].insert(item) {
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{
        BasicBlock, Constant, Instruction, LocalDecl, Mutability, Operand, Place, Projection,
        Rvalue, Terminator, TypeId,
    };

    fn make_locals(mir: &mut MirFunction, count: usize) {
        for i in 0..count {
            mir.locals.push(LocalDecl {
                ty: TypeId(i),
                mutability: Mutability::Mutable,
                name: Some(format!("v{}", i)),
            });
        }
    }

    #[test]
    fn test_move_data_empty() {
        let data = MoveData::new();
        assert_eq!(data.num_paths(), 0);
        assert_eq!(data.num_moves(), 0);
    }

    #[test]
    fn test_move_data_build() {
        let mut mir = MirFunction::new();
        make_locals(&mut mir, 2);

        // v0 = 5; v1 = move v0;
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        });

        let data = MoveData::build_from_mir(&mir);
        assert!(data.num_paths() > 0);
        assert!(data.num_moves() > 0);
        assert!(data.num_inits() > 0);
    }

    #[test]
    fn test_move_tracking() {
        let mut data = MoveData::new();

        let place = Place::local_only(0);
        let path = data.get_or_create_path(place.clone());

        assert!(!data.is_moved(path));

        data.move_outs.push(MoveOut {
            path,
            location: Location {
                block: 0,
                statement: 0,
            },
        });
        data.paths[path].is_moved = true;

        assert!(data.is_moved(path));
    }

    #[test]
    fn test_build_from_mir_storage_dead() {
        let mut mir = MirFunction::new();
        make_locals(&mut mir, 1);

        // v0 = 5; StorageDead(v0);
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
                ),
                Instruction::StorageDead(0),
            ],
            terminator: Terminator::Return { value: None },
        });

        let data = MoveData::build_from_mir(&mir);
        let path = data.find_path(&Place::local_only(0)).unwrap();

        // AO-DROP-SCHEDULE-FIX-01 (S1): StorageDead is a storage-liveness
        // marker, NOT a move. It must NOT mark the path as moved.
        assert!(
            !data.is_moved(path),
            "StorageDead must not mark a path as moved (it is a liveness marker)"
        );
    }

    #[test]
    fn test_build_from_mir_field_access_with_move() {
        let mut mir = MirFunction::new();
        make_locals(&mut mir, 3);

        // v0 = Struct { ... }; v1 = FieldAccess { object: Move(v0), field: "x" }
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::StructConstruct {
                        result_ty: TypeId(0),
                        struct_type: "S".into(),
                        fields: vec![
                            ("x".into(), Operand::Constant(TypeId(0), Constant::Int(1))),
                            ("y".into(), Operand::Constant(TypeId(0), Constant::Int(2))),
                        ],
                    },
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::FieldAccess {
                        result_ty: TypeId(0),
                        object: Operand::Move(TypeId(0), Place::local_only(0)),
                        field: "x".into(),
                        struct_type: "S".into(),
                    },
                ),
            ],
            terminator: Terminator::Return { value: None },
        });

        let data = MoveData::build_from_mir(&mir);
        let struct_path = data.find_path(&Place::local_only(0)).unwrap();

        // FieldAccess with Move(object) should mark the struct as moved
        assert!(
            data.is_moved(struct_path),
            "FieldAccess with Move object should mark the struct as moved"
        );
        assert!(data.num_moves() >= 1, "Should record at least one move-out");
    }

    #[test]
    fn test_build_from_mir_struct_construct() {
        let mut mir = MirFunction::new();
        make_locals(&mut mir, 3);

        // v0 = make_struct(); v1 = { field: move v0, field2: Copy v2 }
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::StructConstruct {
                        result_ty: TypeId(0),
                        struct_type: "S".into(),
                        fields: vec![
                            ("x".into(), Operand::Move(TypeId(0), Place::local_only(0))),
                            ("y".into(), Operand::Constant(TypeId(0), Constant::Int(99))),
                        ],
                    },
                ),
            ],
            terminator: Terminator::Return { value: None },
        });

        let data = MoveData::build_from_mir(&mir);
        let moved_path = data.find_path(&Place::local_only(0)).unwrap();

        // The source of a Move operand in StructConstruct should be marked as moved
        assert!(
            data.is_moved(moved_path),
            "StructConstruct with Move operand should mark source as moved"
        );
    }

    #[test]
    fn test_hierarchical_field_move() {
        let mut data = MoveData::new();

        // Create parent struct local and field path
        let root_place = Place::local_only(0);
        let field_place = Place::Local {
            local: 0,
            projection: vec![Projection::Field(1)],
        };

        let root_id = data.get_or_create_path(root_place.clone());
        let field_id = data.get_or_create_path(field_place.clone());

        // Verify parent-child relationship
        let field_path = data.get_path(field_id).unwrap();
        assert_eq!(field_path.parent, Some(root_id));

        // Move only the field, not the whole struct
        data.move_path_hierarchical(field_id);
        assert!(data.is_moved(field_id));
        assert!(
            !data.is_moved(root_id),
            "Moving a field should NOT move the parent"
        );

        // Check that is_moved_or_child_moved works
        assert!(
            data.is_moved_or_child_moved(root_id),
            "Parent should detect child moves"
        );
    }

    #[test]
    fn test_ancestor_move_propagation() {
        let mut data = MoveData::new();

        let root_place = Place::local_only(0);
        let field_place = Place::Local {
            local: 0,
            projection: vec![Projection::Field(1)],
        };

        let root_id = data.get_or_create_path(root_place.clone());
        let field_id = data.get_or_create_path(field_place.clone());

        // Move the entire struct
        data.move_path_hierarchical(root_id);
        assert!(data.is_moved(root_id));

        // The child should be effectively moved (via ancestor)
        assert!(
            data.is_effectively_moved(field_id),
            "Field should be effectively moved when parent is moved"
        );
        // But NOT directly moved
        assert!(
            !data.is_moved(field_id),
            "Field should not be directly moved"
        );
    }

    #[test]
    fn test_storage_dead_in_build_marks_paths() {
        let mut mir = MirFunction::new();
        make_locals(&mut mir, 2);

        // StorageLive(v0); v0 = 5; StorageDead(v0);
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::StorageLive(0),
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
                ),
                Instruction::StorageDead(0),
            ],
            terminator: Terminator::Return { value: None },
        });

        let data = MoveData::build_from_mir(&mir);
        let path = data.find_path(&Place::local_only(0)).unwrap();

        // AO-DROP-SCHEDULE-FIX-01 (S1): StorageDead must NOT mark as moved
        // (uninitialized). It only ends storage liveness.
        assert!(
            !data.is_moved(path),
            "StorageDead must not mark a path as moved"
        );
    }

    #[test]
    fn test_all_children_moved_check() {
        let mut data = MoveData::new();

        let root_place = Place::local_only(0);
        let f1 = Place::Local {
            local: 0,
            projection: vec![Projection::Field(0)],
        };
        let f2 = Place::Local {
            local: 0,
            projection: vec![Projection::Field(1)],
        };

        let root_id = data.get_or_create_path(root_place.clone());
        data.get_or_create_path(f1.clone());
        data.get_or_create_path(f2.clone());

        // Initially no children moved
        assert!(!data.all_children_moved(root_id));

        // Move both children
        let f1_id = data.find_path(&f1).unwrap();
        let f2_id = data.find_path(&f2).unwrap();
        data.move_path_hierarchical(f1_id);
        data.move_path_hierarchical(f2_id);

        assert!(
            data.all_children_moved(root_id),
            "All children should be marked moved"
        );
    }
}
