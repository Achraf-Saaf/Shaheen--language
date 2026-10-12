//! # Region Inference — استنتاج الأعمار (المناطق)
//!
//! مبني على خوارزمية Rust من `rustc_borrowck::region_infer`
//!
//! يستخدم SCC (المكونات المتصلة بقوة) لحل قيود `'a: 'b`.
//! بدلاً من BFS بسيط، نبني رسم بياني للقيود ونحسب SCCs
//! ثم ننشر القيم حتى نقطة الثبات.

use std::collections::{HashMap, HashSet};

/// معرّف متغير منطقة (region variable)
pub type RegionVid = usize;

/// قيد: المنطقة العليا يجب أن تعيش أطول من المنطقة السفلى
/// `'sup: 'sub` (sup outlives sub)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutlivesConstraint {
    /// المنطقة العليا (التي يجب أن تعيش أطول)
    pub sup: RegionVid,
    /// المنطقة السفلى (التي يجب أن تعيش أقل)
    pub sub: RegionVid,
    /// سطر الكود الذي أنشأ هذا القيد
    pub line: usize,
}

// ============================================================================
// Variance — التباين
// مبني على Rust's rustc_type_ir::Variance
//
// في Rust، كل موقع نوع له تباين يحدد كيف تتدفق الأعمار:
// - Covariant: 'a ≤ 'b ⇒ T<'a> ≤ T<'b> (التأشير، Vec)
// - Contravariant: 'a ≤ 'b ⇒ T<'b> ≤ T<'a> (معاملات الدوال)
// - Invariant: T<'a> و T<'b> غير قابلة للمقارنة (Cell, &mut T)
// - Bivariant: لا علاقة (نادر، أخطاء)
// ============================================================================

/// تباين العلاقة بين المناطق — تماثل Rust's Variance
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variance {
    /// مغاير — 'a ≤ 'b ⇒ T<'a> ≤ T<'b>
    /// مثال: &'a T, Vec<&'a T>
    Covariant,

    /// عكسي مغاير — 'a ≤ 'b ⇒ T<'b> ≤ T<'a>
    /// مثال: fn(&'a T) — المعاملات عكسية
    Contravariant,

    /// ثابت — لا علاقة
    /// مثال: &'a mut T, Cell<&'a T>
    Invariant,

    /// ثنائي — لا علاقة على الإطلاق (نادر)
    /// مثال: الأنواع غير المستخدمة
    Bivariant,
}

impl Variance {
    /// تكوين تباين من تباينين (للمواقع المتداخلة)
    /// مثل Rust's `variance_merge`
    pub fn compose(self, other: Variance) -> Variance {
        match (self, other) {
            // Covariant ∘ X = X
            (Variance::Covariant, v) => v,
            (v, Variance::Covariant) => v,

            // Contravariant ∘ Contravariant = Covariant
            (Variance::Contravariant, Variance::Contravariant) => Variance::Covariant,

            // Contravariant ∘ Covariant = Contravariant

            // Invariant ∘ anything = Invariant
            (Variance::Invariant, _) => Variance::Invariant,
            (_, Variance::Invariant) => Variance::Invariant,

            // Bivariant ∘ anything = Bivariant
            (Variance::Bivariant, _) => Variance::Bivariant,
            (_, Variance::Bivariant) => Variance::Bivariant,
        }
    }

    /// هل هذا التباين يسمح بتقييد 'a ≤ 'b؟
    pub fn allows_le(self) -> bool {
        matches!(self, Variance::Covariant)
    }

    /// هل هذا التباين يسمح بتقييد 'b ≤ 'a؟
    pub fn allows_ge(self) -> bool {
        matches!(self, Variance::Contravariant)
    }

    /// هل هذا التباين يسمح بالتساوي؟
    pub fn allows_eq(self) -> bool {
        matches!(self, Variance::Invariant)
    }
}

/// تباين موقع نوع — يحدد كيف تتدفق الأعمار عبر بنية النوع
#[derive(Debug, Clone)]
pub struct TypeVariance {
    /// موقع التباين (سلسلة من التباينات عبر مسارات النوع)
    path: Vec<Variance>,
}

impl TypeVariance {
    /// إنشاء تباين مغاير (الافتراضي للمراجع)
    pub fn covariant() -> Self {
        Self {
            path: vec![Variance::Covariant],
        }
    }

    /// إنشاء تباين عكسي مغاير
    pub fn contravariant() -> Self {
        Self {
            path: vec![Variance::Contravariant],
        }
    }

    /// إنشاء تباين ثابت
    pub fn invariant() -> Self {
        Self {
            path: vec![Variance::Invariant],
        }
    }

    /// حساب التباين الإجمالي عبر المسار
    pub fn overall(&self) -> Variance {
        self.path
            .iter()
            .copied()
            .reduce(|a, b| a.compose(b))
            .unwrap_or(Variance::Covariant)
    }

    /// هل يسمح بـ 'a ≤ 'b؟
    pub fn allows_subtyping(&self) -> bool {
        self.overall().allows_le()
    }
}

/// مكتبة تباينات الأنواع الأساسية
pub struct VarianceLibrary {
    /// تباينات الأنواع المسجلة
    type_variances: HashMap<String, Vec<Variance>>,
}

impl VarianceLibrary {
    pub fn new() -> Self {
        let mut lib = Self {
            type_variances: HashMap::new(),
        };

        // الأنواع الأساسية
        // &'a T — مغاير في 'a
        lib.register("Ref", vec![Variance::Covariant]);
        // &'a mut T — ثابت في 'a (لا يمكن تضييق عمر مرجع متغير)
        lib.register("RefMut", vec![Variance::Invariant]);
        // Vec<T> — مغاير في T
        lib.register("Vec", vec![Variance::Covariant]);
        // Cell<T> — ثابت في T
        lib.register("Cell", vec![Variance::Invariant]);
        // fn(T) -> U — عكسي في T، مغاير في U
        lib.register("Fn", vec![Variance::Contravariant, Variance::Covariant]);
        // Rc<T> — مغاير في T
        lib.register("Rc", vec![Variance::Covariant]);
        // Arc<T> — مغاير في T
        lib.register("Arc", vec![Variance::Covariant]);

        lib
    }

    /// تسجيل نوع مع تبايناته
    pub fn register(&mut self, type_name: &str, variances: Vec<Variance>) {
        self.type_variances.insert(type_name.to_string(), variances);
    }

    /// الحصول على تباين موقع معين في نوع
    pub fn get_variance(&self, type_name: &str, position: usize) -> Variance {
        self.type_variances
            .get(type_name)
            .and_then(|v| v.get(position).copied())
            .unwrap_or(Variance::Covariant) // الافتراضي: مغاير
    }

    /// الحصول على جميع تباينات نوع
    pub fn get_variances(&self, type_name: &str) -> &[Variance] {
        // نحتاج إرجاع مرجع ثابت — نستخدم HashMap للوصول
        // بسبب قيود borrowing، نرجع Covariant كافتراضي
        match self.type_variances.get(type_name) {
            Some(v) => v.as_slice(),
            None => &[Variance::Covariant],
        }
    }
}

/// مجموعة قيود البقاء — تماثل Rust's OutlivesConstraintSet
#[derive(Debug, Clone, Default)]
pub struct OutlivesConstraintSet {
    constraints: Vec<OutlivesConstraint>,
}

impl OutlivesConstraintSet {
    pub fn new() -> Self {
        Self {
            constraints: Vec::new(),
        }
    }

    /// إضافة قيد `'sup: 'sub`
    pub fn push(&mut self, constraint: OutlivesConstraint) {
        // 'a: 'a غير مفيد
        if constraint.sup != constraint.sub {
            self.constraints.push(constraint);
        }
    }

    pub fn len(&self) -> usize {
        self.constraints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.constraints.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &OutlivesConstraint> {
        self.constraints.iter()
    }
}

/// رسم بياني للقيود — تماثل Rust's ConstraintGraph
/// كل حافة تمثل قيد `'a: 'b` (من `a` إلى `b`)
#[derive(Debug, Clone)]
pub struct ConstraintGraph {
    /// الحارات من sup إلى sub
    edges: HashMap<RegionVid, Vec<RegionVid>>,
    /// الحارات العكسية من sub إلى sup
    reverse_edges: HashMap<RegionVid, Vec<RegionVid>>,
    /// جميع العقد
    nodes: HashSet<RegionVid>,
}

impl ConstraintGraph {
    /// بناء الرسم البياني من مجموعة القيود
    pub fn build(constraints: &OutlivesConstraintSet) -> Self {
        let mut edges: HashMap<RegionVid, Vec<RegionVid>> = HashMap::new();
        let mut reverse_edges: HashMap<RegionVid, Vec<RegionVid>> = HashMap::new();
        let mut nodes = HashSet::new();

        for c in constraints.iter() {
            edges.entry(c.sup).or_default().push(c.sub);
            reverse_edges.entry(c.sub).or_default().push(c.sup);
            nodes.insert(c.sup);
            nodes.insert(c.sub);
        }

        Self {
            edges,
            reverse_edges,
            nodes,
        }
    }

    /// الجيران الخارجون منعقدة
    pub fn successors(&self, node: RegionVid) -> &[RegionVid] {
        self.edges.get(&node).map_or(&[], |v| v.as_slice())
    }

    /// الجيران الداخلون لعقدة
    pub fn predecessors(&self, node: RegionVid) -> &[RegionVid] {
        self.reverse_edges.get(&node).map_or(&[], |v| v.as_slice())
    }

    pub fn nodes(&self) -> impl Iterator<Item = RegionVid> + '_ {
        self.nodes.iter().copied()
    }
}

/// معرّف SCC (المكون المتصل بقوة)
pub type SccIndex = usize;

/// SCC: المكونات المتصلة بقوة — تماثل Rust's ConstraintSccs
/// من Tarjan's algorithm
#[derive(Debug, Clone)]
pub struct SccComputation {
    /// SCC الذي تنتمي إليه كل عقدة
    node_to_scc: HashMap<RegionVid, SccIndex>,
    /// عقد كل SCC
    scc_members: Vec<Vec<RegionVid>>,
    /// رسم بياني بين SCCs
    scc_graph: HashMap<SccIndex, Vec<SccIndex>>,
}

impl SccComputation {
    /// حساب SCCs باستخدام خوارزمية Tarjan
    pub fn compute(graph: &ConstraintGraph) -> Self {
        let mut state = TarjanState {
            index: 0,
            stack: Vec::new(),
            on_stack: HashSet::new(),
            node_index: HashMap::new(),
            node_lowlink: HashMap::new(),
            node_to_scc: HashMap::new(),
            scc_members: Vec::new(),
        };

        let nodes: Vec<RegionVid> = graph.nodes().collect();
        for &node in &nodes {
            if !state.node_index.contains_key(&node) {
                tarjan_strongconnect(node, graph, &mut state);
            }
        }

        // بناء رسم SCC البياني
        let mut scc_graph: HashMap<SccIndex, Vec<SccIndex>> = HashMap::new();
        for from_node in graph.nodes() {
            let from_scc = state.node_to_scc[&from_node];
            for to_node in graph.successors(from_node) {
                let to_scc = state.node_to_scc[to_node];
                if from_scc != to_scc {
                    scc_graph.entry(from_scc).or_default().push(to_scc);
                }
            }
        }
        // إزالة المكررات
        for neighbors in scc_graph.values_mut() {
            neighbors.sort();
            neighbors.dedup();
        }

        Self {
            node_to_scc: state.node_to_scc,
            scc_members: state.scc_members,
            scc_graph,
        }
    }

    /// الحصول على SCC لعقدة
    pub fn scc_of(&self, node: RegionVid) -> SccIndex {
        self.node_to_scc[&node]
    }

    /// أعضاء SCC
    pub fn members(&self, scc: SccIndex) -> &[RegionVid] {
        self.scc_members.get(scc).map_or(&[], |v| v.as_slice())
    }

    /// الجيران الخارجون من SCC
    pub fn successors(&self, scc: SccIndex) -> &[SccIndex] {
        self.scc_graph.get(&scc).map_or(&[], |v| v.as_slice())
    }

    /// عدد SCCs
    pub fn num_sccs(&self) -> usize {
        self.scc_members.len()
    }

    /// هل هذا SCC يحتوي على منطقة عالمية (static أو named)?
    pub fn scc_contains_universal(
        &self,
        scc: SccIndex,
        universal_regions: &HashSet<RegionVid>,
    ) -> bool {
        self.members(scc)
            .iter()
            .any(|r| universal_regions.contains(r))
    }
}

/// حالة خوارزمية Tarjan
struct TarjanState {
    index: usize,
    stack: Vec<RegionVid>,
    on_stack: HashSet<RegionVid>,
    node_index: HashMap<RegionVid, usize>,
    node_lowlink: HashMap<RegionVid, usize>,
    node_to_scc: HashMap<RegionVid, SccIndex>,
    scc_members: Vec<Vec<RegionVid>>,
}

/// خوارزمية Tarjan لحساب SCC
fn tarjan_strongconnect(v: RegionVid, graph: &ConstraintGraph, state: &mut TarjanState) {
    state.node_index.insert(v, state.index);
    state.node_lowlink.insert(v, state.index);
    state.index += 1;
    state.stack.push(v);
    state.on_stack.insert(v);

    let successors = graph.successors(v).to_vec();
    for &w in &successors {
        if !state.node_index.contains_key(&w) {
            tarjan_strongconnect(w, graph, state);
            let w_lowlink = state.node_lowlink[&w];
            let v_lowlink = state.node_lowlink[&v];
            state.node_lowlink.insert(v, v_lowlink.min(w_lowlink));
        } else if state.on_stack.contains(&w) {
            let w_index = state.node_index[&w];
            let v_lowlink = state.node_lowlink[&v];
            state.node_lowlink.insert(v, v_lowlink.min(w_index));
        }
    }

    // إذا v عقدة جذر، اجمع SCC
    if state.node_lowlink[&v] == state.node_index[&v] {
        let mut scc = Vec::new();
        loop {
            let w = state.stack.pop().unwrap();
            state.on_stack.remove(&w);
            let scc_idx = state.scc_members.len();
            state.node_to_scc.insert(w, scc_idx);
            scc.push(w);
            if w == v {
                break;
            }
        }
        state.scc_members.push(scc);
    }
}

/// قيم المنطقة: مجموعة النقاط (block, statement) التي تعيش فيها
#[derive(Debug, Clone, Default)]
pub struct RegionValues {
    /// النقاط التي تعيش فيها المنطقة
    points: HashMap<RegionVid, HashSet<(usize, usize)>>,
    /// المناطق العالمية التي تشملها
    universal_outlives: HashMap<RegionVid, HashSet<RegionVid>>,
}

impl RegionValues {
    pub fn new() -> Self {
        Self {
            points: HashMap::new(),
            universal_outlives: HashMap::new(),
        }
    }

    /// إضافة نقطة لنطاق منطقة
    pub fn add_point(&mut self, region: RegionVid, point: (usize, usize)) -> bool {
        self.points.entry(region).or_default().insert(point)
    }

    /// هل المنطقة حية في نقطة معينة؟
    pub fn contains_point(&self, region: RegionVid, point: &(usize, usize)) -> bool {
        self.points
            .get(&region)
            .map_or(false, |pts| pts.contains(point))
    }

    /// إضافة علاقة بقاء عالمية: `region` يعيش بما أن `universal` يعيش
    pub fn add_universal_outlives(&mut self, region: RegionVid, universal: RegionVid) -> bool {
        self.universal_outlives
            .entry(region)
            .or_default()
            .insert(universal)
    }

    /// هل region يعيش بما أن universal يعيش؟
    pub fn outlives_universal(&self, region: RegionVid, universal: RegionVid) -> bool {
        self.universal_outlives
            .get(&region)
            .map_or(false, |s| s.contains(&universal))
    }

    /// دمج قيم من منطقة مصدر إلى منطقة هدف
    pub fn merge_from(&mut self, target: RegionVid, source: RegionVid) -> bool {
        let mut changed = false;

        if let Some(source_points) = self.points.get(&source).cloned() {
            let target_points = self.points.entry(target).or_default();
            for pt in source_points {
                if target_points.insert(pt) {
                    changed = true;
                }
            }
        }

        if let Some(source_universals) = self.universal_outlives.get(&source).cloned() {
            let target_universals = self.universal_outlives.entry(target).or_default();
            for u in source_universals {
                if target_universals.insert(u) {
                    changed = true;
                }
            }
        }

        changed
    }
}

/// سياق استنتاج المنطقة — يحل القيود وينشر القيم
/// تماثل Rust's RegionInferenceContext
pub struct RegionInferenceContext {
    /// القيود
    constraints: OutlivesConstraintSet,
    /// الرسم البياني
    #[allow(dead_code)]
    graph: ConstraintGraph,
    /// SCCs
    sccs: SccComputation,
    /// قيم كل منطقة
    region_values: RegionValues,
    /// المناطق العالمية (static, 'a, 'b, ...)
    universal_regions: HashSet<RegionVid>,
    /// عدد متغيرات المنطقة
    #[allow(dead_code)]
    num_region_vars: usize,
}

impl RegionInferenceContext {
    /// إنشاء سياق استنتاج منطقة جديد
    pub fn new(
        constraints: OutlivesConstraintSet,
        universal_regions: HashSet<RegionVid>,
    #[allow(dead_code)]
    num_region_vars: usize,
    ) -> Self {
        let graph = ConstraintGraph::build(&constraints);
        let sccs = SccComputation::compute(&graph);
        let region_values = RegionValues::new();

        Self {
            constraints,
            graph,
            sccs,
            region_values,
            universal_regions,
            num_region_vars,
        }
    }

    /// حل القيود: نشر قيم المنطقة حتى نقطة الثبات
    /// هذه هي الخوارزمية الأساسية من Rust
    pub fn solve(&mut self) {
        // الخطوة 1: تهيئة — كل منطقة عالمية تعيش في كل النقاط
        for &universal in &self.universal_regions.clone() {
            // المنطقة العالمية 'static تعيش دائماً
            // المناطق العالمية الأخرى تعيش في نطاقها
            self.region_values
                .add_universal_outlives(universal, universal);
        }

        // الخطوة 2: نشر عبر SCCs
        // إذا كان `a: b` و `b` حية في نقطة p، فإن `a` حية في p
        // عبر SCCs: إذا SCC_A → SCC_B، ت распростر من B إلى A
        let mut changed = true;
        let mut iterations = 0;
        let max_iterations = 100; // حماية من حلقات لانهائية

        while changed && iterations < max_iterations {
            changed = false;
            iterations += 1;

            // نشر عبر قيود البقاء
            for constraint in self.constraints.iter() {
                let sup = constraint.sup;
                let sub = constraint.sub;

                // ت распростر النقاط من sub إلى sup
                let sub_points = self
                    .region_values
                    .points
                    .get(&sub)
                    .cloned()
                    .unwrap_or_default();
                for &point in &sub_points {
                    if self.region_values.add_point(sup, point) {
                        changed = true;
                    }
                }

                // ت распростر العلاقات العالمية
                let sub_universals = self
                    .region_values
                    .universal_outlives
                    .get(&sub)
                    .cloned()
                    .unwrap_or_default();
                for &universal in &sub_universals {
                    if self.region_values.add_universal_outlives(sup, universal) {
                        changed = true;
                    }
                }
            }

            // نشر عبر SCCs — كل أعضاء SCC يجب أن تتقاسم نفس القيم
            for scc_idx in 0..self.sccs.num_sccs() {
                let members = self.sccs.members(scc_idx).to_vec();
                // جمع كل القيم من جميع الأعضاء
                let mut all_points = HashSet::new();
                let mut all_universals = HashSet::new();

                for &member in &members {
                    if let Some(pts) = self.region_values.points.get(&member) {
                        all_points.extend(pts.iter().copied());
                    }
                    if let Some(uns) = self.region_values.universal_outlives.get(&member) {
                        all_universals.extend(uns.iter().copied());
                    }
                }

                // تطبيق على جميع الأعضاء
                for &member in &members {
                    for &pt in &all_points {
                        if self.region_values.add_point(member, pt) {
                            changed = true;
                        }
                    }
                    for &u in &all_universals {
                        if self.region_values.add_universal_outlives(member, u) {
                            changed = true;
                        }
                    }
                }
            }
        }
    }

    /// إضافة نقطة حياة لمنطقة
    pub fn add_live_point(&mut self, region: RegionVid, block: usize, statement: usize) {
        self.region_values.add_point(region, (block, statement));
    }

    /// هل منطقة حية في نقطة معينة؟
    pub fn region_live_at(&self, region: RegionVid, block: usize, statement: usize) -> bool {
        self.region_values
            .contains_point(region, &(block, statement))
    }

    /// هل `'a: 'b` محقق؟
    pub fn outlives_satisfied(&self, a: RegionVid, b: RegionVid) -> bool {
        // للمناطق العالمية، نتحقق من العلاقات
        if self.universal_regions.contains(&a) && self.universal_regions.contains(&b) {
            // 'a: 'a always true
            if a == b {
                return true;
            }
            // Check if there's an explicit outlives relationship
            return self.region_values.outlives_universal(a, b);
        }

        // 'static always outlives everything
        if self.universal_regions.contains(&a) {
            // Only 'static (region 0) is guaranteed to outlive everything
            // Other universal regions must have explicit constraints
            if a == 0 {
                return true;
            }
            return self.region_values.outlives_universal(a, b);
        }

        // للمناطق الوجودية، نتحقق من أن a ت涵盖 جميع نقاط b
        let b_points = self.region_values.points.get(&b);
        let a_points = self.region_values.points.get(&a);

        match (a_points, b_points) {
            (Some(a_pts), Some(b_pts)) => b_pts.iter().all(|pt| a_pts.contains(pt)),
            (None, Some(_)) => false, // a لا تحتوي على نقاط لكن b تحتوي
            (_, None) => true,        // b لا تحتوي على نقاط → القيد محقق
        }
    }

    /// التحقق من أن جميع القيود محققة
    /// يرجع قائمة بالقيود المخالفة
    pub fn check_all_constraints(&self) -> Vec<OutlivesConstraint> {
        let mut violations = Vec::new();
        for constraint in self.constraints.iter() {
            if !self.outlives_satisfied(constraint.sup, constraint.sub) {
                violations.push(*constraint);
            }
        }
        violations
    }

    /// الحصول على عدد SCCs
    pub fn num_sccs(&self) -> usize {
        self.sccs.num_sccs()
    }

    /// الحصول على SCC لمنطقة
    pub fn scc_of(&self, region: RegionVid) -> SccIndex {
        self.sccs.scc_of(region)
    }
}

// ============================================================================
// UniversalRegions — المناطق العالمية للدالة
// مبني على Rust's rustc_borrowck::universal_regions
// ============================================================================

/// تصنيف المنطقة العالمية — تماثل Rust's RegionClassification
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionClassification {
    /// منطقة عالمية خارجية (من معاملات الدالة)
    External,
    /// منطقة عالمية داخلية (معرّفة داخل الدالة)
    /// تعيش فقط في نطاقها
    EarlyBound,
    /// منطقة متأخرة الربط (for<'a>)
    LateBound,
}

/// تعريف منطقة — تماثل Rust's RegionDefinition
#[derive(Debug, Clone)]
pub struct RegionDefinition {
    /// هل هذه منطقة عالمية؟
    pub is_universal: bool,
    /// تصنيف المنطقة
    pub classification: RegionClassification,
    /// هل منطقة 'static؟
    pub is_static: bool,
    /// معرّف المنطقة الخارجية (إذا كانت داخلية)
    pub external_name: Option<String>,
}

/// المناطق العالمية للدالة — تماثل Rust's UniversalRegions
///
/// في Rust، كل دالة لها:
/// - 'static — تعيش دائماً
/// - مناطق من معاملات الدالة (external)
/// - مناطق من أنواع الإرجاع
/// - مناطق متأخرة الربط (for<'a>)
///
/// هذا الهيكل يتتبع كل هذه المناطق وتصنيفاتها
pub struct UniversalRegions {
    /// 'static region ID
    pub fr_static: RegionVid,
    /// منطقة جسم الدالة (تشمل كل شيء داخل الدالة)
    pub fr_fn_body: RegionVid,
    /// تعريفات جميع المناطق
    definitions: Vec<RegionDefinition>,
    /// المناطق المبكرة الربط (من معاملات الدالة)
    early_bound: Vec<RegionVid>,
    /// المناطق المتأخرة الربط
    late_bound: Vec<RegionVid>,
    /// المناطق الخارجية
    external: Vec<RegionVid>,
    /// قيود العلاقات بين المناطق العالمية
    relations: OutlivesConstraintSet,
}

impl UniversalRegions {
    /// إنشاء مناطق عالمية جديدة للدالة
    pub fn new() -> Self {
        let mut definitions = Vec::new();

        // 'static — المنطقة الأولى
        definitions.push(RegionDefinition {
            is_universal: true,
            classification: RegionClassification::External,
            is_static: true,
            external_name: Some("'static".to_string()),
        });

        // منطقة جسم الدالة
        definitions.push(RegionDefinition {
            is_universal: true,
            classification: RegionClassification::External,
            is_static: false,
            external_name: Some("'fn_body".to_string()),
        });

        Self {
            fr_static: 0,
            fr_fn_body: 1,
            definitions,
            early_bound: Vec::new(),
            late_bound: Vec::new(),
            external: Vec::new(),
            relations: OutlivesConstraintSet::new(),
        }
    }

    /// إضافة منطقة مبكرة الربط (معامل دالة)
    pub fn add_early_bound_region(&mut self, name: Option<String>) -> RegionVid {
        let id = self.definitions.len();
        self.definitions.push(RegionDefinition {
            is_universal: true,
            classification: RegionClassification::EarlyBound,
            is_static: false,
            external_name: name,
        });
        self.early_bound.push(id);
        id
    }

    /// إضافة منطقة متأخرة الربط (for<'a>)
    pub fn add_late_bound_region(&mut self, name: Option<String>) -> RegionVid {
        let id = self.definitions.len();
        self.definitions.push(RegionDefinition {
            is_universal: true,
            classification: RegionClassification::LateBound,
            is_static: false,
            external_name: name,
        });
        self.late_bound.push(id);
        id
    }

    /// إضافة منطقة خارجية
    pub fn add_external_region(&mut self, name: Option<String>) -> RegionVid {
        let id = self.definitions.len();
        self.definitions.push(RegionDefinition {
            is_universal: true,
            classification: RegionClassification::External,
            is_static: false,
            external_name: name,
        });
        self.external.push(id);
        id
    }

    /// إضافة قيد `'sup: 'sub`
    pub fn add_outlives(&mut self, sup: RegionVid, sub: RegionVid) {
        self.relations
            .push(OutlivesConstraint { sup, sub, line: 0 });
    }

    /// الوصول إلى قيود العلاقات العالمية
    pub fn outlives_relations(&self) -> &OutlivesConstraintSet {
        &self.relations
    }

    /// الحصول على تعريف منطقة
    pub fn get_definition(&self, region: RegionVid) -> Option<&RegionDefinition> {
        self.definitions.get(region)
    }

    /// هل المنطقة هي 'static؟
    pub fn is_static(&self, region: RegionVid) -> bool {
        self.definitions.get(region).map_or(false, |d| d.is_static)
    }

    /// هل المنطقة عالمية؟
    pub fn is_universal(&self, region: RegionVid) -> bool {
        self.definitions
            .get(region)
            .map_or(false, |d| d.is_universal)
    }

    /// جمع كل المناطق العالمية
    pub fn universal_regions(&self) -> HashSet<RegionVid> {
        (0..self.definitions.len())
            .filter(|&i| self.definitions[i].is_universal)
            .collect()
    }

    /// عدد المناطق
    pub fn num_regions(&self) -> usize {
        self.definitions.len()
    }

    /// هل 'a: 'b محقق تلقائياً (لأن 'a = 'static)؟
    pub fn is_trivial_outlives(&self, sup: RegionVid, sub: RegionVid) -> bool {
        // 'static: 'x دائماً true
        if self.is_static(sup) {
            return true;
        }
        // 'x: 'x دائماً true
        if sup == sub {
            return true;
        }
        false
    }

    /// التحقق من أن جميع قيود المناطق العالمية محققة
    pub fn verify(&self, regioncx: &RegionInferenceContext) -> Vec<String> {
        let mut errors = Vec::new();

        for constraint in self.relations.iter() {
            if !regioncx.outlives_satisfied(constraint.sup, constraint.sub) {
                let sup_name = self
                    .definitions
                    .get(constraint.sup)
                    .and_then(|d| d.external_name.as_ref())
                    .map(|s| s.as_str())
                    .unwrap_or("?");
                let sub_name = self
                    .definitions
                    .get(constraint.sub)
                    .and_then(|d| d.external_name.as_ref())
                    .map(|s| s.as_str())
                    .unwrap_or("?");
                errors.push(format!(
                    "قيد بقاء مخالف: '{}' يجب أن تعيش أطول من '{}'",
                    sup_name, sub_name
                ));
            }
        }

        errors
    }
}

// ============================================================================
// TypeTest — اختبارات типа outlives
// مبني على Rust's rustc_borrowck::region_infer::TypeTest
// ============================================================================

/// نوع اختبار البقاء — تماثل Rust's TypeTest
///
/// في Rust: عندما يكون لديك `T: 'a`، يجب التحقق من أن
/// كل منطقة في T تعيش أطول من 'a
#[derive(Debug, Clone)]
pub struct TypeTest {
    /// المنطقة التي يجب أن يعيشها النوع
    pub lower_bound: RegionVid,
    /// نوع الاختبار
    pub kind: TypeTestKind,
    /// مصدر القيد (للالتشخيص)
    pub origin: String,
}

/// نوع اختبار البقاء
#[derive(Debug, Clone)]
pub enum TypeTestKind {
    /// اختبار بقاء بسيط: `T: 'a`
    /// يجب أن تعيش كل منطقة في T أطول من 'a
    TypeOutlives {
        /// نوع مركب — المناطق الفرعية
        regions: Vec<RegionVid>,
    },
    /// اختبار بقاء منطقة مرجع: `&'a T: 'b`
    /// `'a: 'b`
    RegionOutlives {
        /// المنطقة العليا
        sup: RegionVid,
        /// المنطقة السفلى
        sub: RegionVid,
    },
}

/// فاحص اختبارات النوع
pub struct TypeTestChecker {
    /// الاختبارات المطلوبة
    tests: Vec<TypeTest>,
}

impl TypeTestChecker {
    pub fn new() -> Self {
        Self { tests: Vec::new() }
    }

    /// إضافة اختبار بقاء نوع: `T: 'a`
    pub fn add_type_outlives(
        &mut self,
        type_regions: Vec<RegionVid>,
        lower_bound: RegionVid,
        origin: String,
    ) {
        self.tests.push(TypeTest {
            lower_bound,
            kind: TypeTestKind::TypeOutlives {
                regions: type_regions,
            },
            origin,
        });
    }

    /// إضافة اختبار بقاء منطقة: `'a: 'b`
    pub fn add_region_outlives(&mut self, sup: RegionVid, sub: RegionVid, origin: String) {
        self.tests.push(TypeTest {
            lower_bound: sub,
            kind: TypeTestKind::RegionOutlives { sup, sub },
            origin,
        });
    }

    /// التحقق من جميع الاختبارات
    pub fn verify_all(&self, regioncx: &RegionInferenceContext) -> Vec<String> {
        let mut errors = Vec::new();

        for test in &self.tests {
            match &test.kind {
                TypeTestKind::TypeOutlives { regions } => {
                    for &region in regions {
                        if !regioncx.outlives_satisfied(region, test.lower_bound) {
                            errors.push(format!(
                                "اختبار بقاء النوع فشل: المنطقة {} لا تعيش أطول من {} ({})",
                                region, test.lower_bound, test.origin
                            ));
                        }
                    }
                }
                TypeTestKind::RegionOutlives { sup, sub } => {
                    if !regioncx.outlives_satisfied(*sup, *sub) {
                        errors.push(format!(
                            "اختبار بقاء المنطقة فشل: '{}' لا تعيش أطول من '{}' ({})",
                            sup, sub, test.origin
                        ));
                    }
                }
            }
        }

        errors
    }

    /// عدد الاختبارات
    pub fn len(&self) -> usize {
        self.tests.len()
    }
}

// ============================================================================
// ClosureRegionRequirements — متطلبات مناطق الـ Closure
// مبني على Rust's rustc_borrowck::region_infer::ClosureRegionRequirements
// ============================================================================

/// متطلب خروج منطقة من closure — تماثل Rust's ClosureOutlivesSubject
#[derive(Debug, Clone)]
pub enum ClosureOutlivesSubject {
    /// منطقة يجب أن تخرج
    Region(RegionVid),
    /// نوع يجب أن يخرج
    Type(String),
}

/// متطلب بقاء closure — تماثل Rust's ClosureRegionRequirement
#[derive(Debug, Clone)]
pub struct ClosureRegionRequirement {
    /// الموضوع (منطقة أو نوع) الذي يجب أن يخرج
    pub subject: ClosureOutlivesSubject,
    /// المنطقة الدنيا (يجب أن يعيش أطول منها)
    pub lower_bound: RegionVid,
    /// هل القيد من منطقة معينة؟
    pub point: Option<(usize, usize)>,
}

/// متطلبات مناطق closure — تماثل Rust's ClosureRegionRequirements
///
/// عندما تحلل Rust closure، تحتفظ بمتطلبات البقاء التي اكتشفتها
/// ثم تنشر هذه المتطلبات إلى الدالة الأم
pub struct ClosureRegionRequirements {
    /// المتطلبات المكتشفة
    pub requirements: Vec<ClosureRegionRequirement>,
    /// المناطق التي يجب أن تُنشر
    pub propagate_regions: Vec<RegionVid>,
}

impl ClosureRegionRequirements {
    pub fn new() -> Self {
        Self {
            requirements: Vec::new(),
            propagate_regions: Vec::new(),
        }
    }

    /// إضافة متطلب بقاء منطقة
    pub fn add_region_requirement(
        &mut self,
        region: RegionVid,
        lower_bound: RegionVid,
        point: Option<(usize, usize)>,
    ) {
        self.requirements.push(ClosureRegionRequirement {
            subject: ClosureOutlivesSubject::Region(region),
            lower_bound,
            point,
        });
    }

    /// إضافة متطلب بقاء نوع
    pub fn add_type_requirement(
        &mut self,
        type_name: String,
        lower_bound: RegionVid,
        point: Option<(usize, usize)>,
    ) {
        self.requirements.push(ClosureRegionRequirement {
            subject: ClosureOutlivesSubject::Type(type_name),
            lower_bound,
            point,
        });
    }

    /// تسجيل منطقة للنشر إلى الدالة الأم
    pub fn propagate_region(&mut self, region: RegionVid) {
        if !self.propagate_regions.contains(&region) {
            self.propagate_regions.push(region);
        }
    }

    /// تطبيق المتطلبات على سياق منطقة الدالة الأم
    pub fn apply_to_parent(
        &self,
        parent_ctx: &mut RegionInferenceContext,
        region_mapping: &HashMap<RegionVid, RegionVid>,
    ) -> Vec<String> {
        let mut errors = Vec::new();

        for req in &self.requirements {
            match &req.subject {
                ClosureOutlivesSubject::Region(closure_region) => {
                    // حوّل منطقة closure إلى منطقة الأب
                    if let Some(&parent_region) = region_mapping.get(closure_region) {
                        let parent_lower = region_mapping
                            .get(&req.lower_bound)
                            .copied()
                            .unwrap_or(req.lower_bound);

                        // إضافة قيد إلى سياق الأب
                        parent_ctx.add_live_point(parent_region, 0, 0);
                        parent_ctx.add_live_point(parent_lower, 0, 0);
                    }
                }
                ClosureOutlivesSubject::Type(type_name) => {
                    errors.push(format!(
                        "متطلبات closure: النوع '{}' يجب أن يعيش أطول من المنطقة {}",
                        type_name, req.lower_bound
                    ));
                }
            }
        }

        errors
    }

    /// هل هناك متطلبات؟
    pub fn is_empty(&self) -> bool {
        self.requirements.is_empty()
    }

    /// عدد المتطلبات
    pub fn len(&self) -> usize {
        self.requirements.len()
    }
}

/// التحقق من قيود البقاء في MIR
/// يجمع القيود من MIR ويحلها
pub fn validate_region_constraints(
    _mir: &crate::mir::MirFunction,
    borrows: &[crate::mir::BorrowData],
) -> Vec<String> {
    let mut errors = Vec::new();
    let mut constraints = OutlivesConstraintSet::new();
    let mut universal_regions = HashSet::new();

    // جمع المناطق العالمية من الاستعارات
    for (idx, borrow) in borrows.iter().enumerate() {
        universal_regions.insert(idx);

        // إذا كانت استعارة مشتركة، إضافة قيد `'static: 'borrow`
        if borrow.kind == crate::mir::BorrowKind::Shared {
            constraints.push(OutlivesConstraint {
                sup: borrows.len(), // 'static = أعلى معرّف
                sub: idx,
                line: 0,
            });
        }
    }

    // إضافة 'static كمنطقة عالمية
    let static_id = borrows.len();
    universal_regions.insert(static_id);

    let num_vars = borrows.len() + 1;
    let mut ctx = RegionInferenceContext::new(constraints, universal_regions, num_vars);

    // إضافة نقاط الحياة
    for (idx, _borrow) in borrows.iter().enumerate() {
        // الاستعارة حية في موقعها
        ctx.add_live_point(idx, 0, idx);
    }

    // حل القيود
    ctx.solve();

    // التحقق
    let violations = ctx.check_all_constraints();
    for violation in violations {
        errors.push(format!(
            "قيد البقاء مخالف: المنطقة {} يجب أن تعيش أطول من المنطقة {} (السطر {})",
            violation.sup, violation.sub, violation.line
        ));
    }

    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scc_simple() {
        // أ → ب → ج (لا يوجد دورة)
        let mut constraints = OutlivesConstraintSet::new();
        constraints.push(OutlivesConstraint {
            sup: 0,
            sub: 1,
            line: 0,
        });
        constraints.push(OutlivesConstraint {
            sup: 1,
            sub: 2,
            line: 0,
        });

        let graph = ConstraintGraph::build(&constraints);
        let sccs = SccComputation::compute(&graph);

        // كل عقدة في SCC منفصل
        assert_eq!(sccs.num_sccs(), 3);
    }

    #[test]
    fn test_scc_cycle() {
        // أ → ب → أ (دورة → SCC واحد)
        let mut constraints = OutlivesConstraintSet::new();
        constraints.push(OutlivesConstraint {
            sup: 0,
            sub: 1,
            line: 0,
        });
        constraints.push(OutlivesConstraint {
            sup: 1,
            sub: 0,
            line: 0,
        });

        let graph = ConstraintGraph::build(&constraints);
        let sccs = SccComputation::compute(&graph);

        // الدورة → SCC واحد يحتوي على كلتا العقدتين
        assert_eq!(sccs.num_sccs(), 1);
        assert_eq!(sccs.members(0).len(), 2);
    }

    #[test]
    fn test_constraint_solving() {
        let mut constraints = OutlivesConstraintSet::new();
        constraints.push(OutlivesConstraint {
            sup: 0,
            sub: 1,
            line: 0,
        });

        let mut universal = HashSet::new();
        universal.insert(0);
        universal.insert(1);

        let mut ctx = RegionInferenceContext::new(constraints, universal, 2);

        // إضافة حياة للمنطقة 1
        ctx.add_live_point(1, 0, 0);

        // حل
        ctx.solve();

        // المنطقة 0 يجب أن تعيش أيضاً في (0,0) بسبب '0: '1
        assert!(ctx.region_live_at(0, 0, 0));
    }

    #[test]
    fn test_outlives_satisfied() {
        let mut constraints = OutlivesConstraintSet::new();
        constraints.push(OutlivesConstraint {
            sup: 0,
            sub: 1,
            line: 0,
        });

        let mut universal = HashSet::new();
        universal.insert(0);

        let mut ctx = RegionInferenceContext::new(constraints, universal, 2);
        ctx.add_live_point(0, 0, 0);
        ctx.add_live_point(1, 0, 0);
        ctx.solve();

        assert!(ctx.outlives_satisfied(0, 1));
    }

    #[test]
    fn test_region_values_merge() {
        let mut values = RegionValues::new();
        values.add_point(0, (0, 0));
        values.add_point(0, (0, 1));
        values.add_point(1, (0, 2));

        let changed = values.merge_from(0, 1);
        assert!(changed);
        assert!(values.contains_point(0, &(0, 2)));
    }

    // ========================================================================
    // UniversalRegions Tests
    // ========================================================================

    #[test]
    fn test_universal_regions_basic() {
        let ur = UniversalRegions::new();
        assert!(ur.is_static(ur.fr_static));
        assert!(ur.is_universal(ur.fr_static));
        assert!(ur.is_universal(ur.fr_fn_body));
        assert!(!ur.is_static(ur.fr_fn_body));
    }

    #[test]
    fn test_universal_regions_add_early_bound() {
        let mut ur = UniversalRegions::new();
        let r1 = ur.add_early_bound_region(Some("'a".to_string()));
        let r2 = ur.add_early_bound_region(Some("'b".to_string()));

        assert!(ur.is_universal(r1));
        assert!(ur.is_universal(r2));
        assert_eq!(ur.early_bound.len(), 2);
    }

    #[test]
    fn test_universal_regions_add_late_bound() {
        let mut ur = UniversalRegions::new();
        let r = ur.add_late_bound_region(Some("'a".to_string()));

        assert!(ur.is_universal(r));
        assert_eq!(ur.late_bound.len(), 1);
    }

    #[test]
    fn test_universal_regions_trivial_outlives() {
        let mut ur = UniversalRegions::new();
        let r1 = ur.add_early_bound_region(Some("'a".to_string()));

        // 'static: 'a is always true
        assert!(ur.is_trivial_outlives(ur.fr_static, r1));
        // 'a: 'a is always true
        assert!(ur.is_trivial_outlives(r1, r1));
        // 'a: 'static is NOT always true
        assert!(!ur.is_trivial_outlives(r1, ur.fr_static));
    }

    #[test]
    fn test_universal_regions_collection() {
        let mut ur = UniversalRegions::new();
        ur.add_early_bound_region(Some("'a".to_string()));
        ur.add_early_bound_region(Some("'b".to_string()));

        let universal = ur.universal_regions();
        assert!(universal.contains(&ur.fr_static));
        assert!(universal.contains(&ur.fr_fn_body));
        assert_eq!(universal.len(), 4); // static + fn_body + 'a + 'b
    }

    // ========================================================================
    // TypeTest Tests
    // ========================================================================

    #[test]
    fn test_type_test_checker() {
        let mut checker = TypeTestChecker::new();
        checker.add_region_outlives(0, 1, "test".to_string());
        assert_eq!(checker.len(), 1);
    }

    #[test]
    fn test_type_test_verify() {
        let mut constraints = OutlivesConstraintSet::new();
        constraints.push(OutlivesConstraint {
            sup: 0,
            sub: 1,
            line: 0,
        });

        let mut universal = HashSet::new();
        universal.insert(0);
        universal.insert(1);

        let mut ctx = RegionInferenceContext::new(constraints, universal, 2);
        ctx.add_live_point(0, 0, 0);
        ctx.add_live_point(1, 0, 0);
        ctx.solve();

        let mut checker = TypeTestChecker::new();
        checker.add_region_outlives(0, 1, "test".to_string());

        let errors = checker.verify_all(&ctx);
        assert!(errors.is_empty());
    }

    // ========================================================================
    // ClosureRegionRequirements Tests
    // ========================================================================

    #[test]
    fn test_closure_requirements_empty() {
        let reqs = ClosureRegionRequirements::new();
        assert!(reqs.is_empty());
        assert_eq!(reqs.len(), 0);
    }

    #[test]
    fn test_closure_requirements_add() {
        let mut reqs = ClosureRegionRequirements::new();
        reqs.add_region_requirement(0, 1, None);
        reqs.add_type_requirement("String".to_string(), 2, None);

        assert_eq!(reqs.len(), 2);
        assert!(!reqs.is_empty());
    }

    #[test]
    fn test_closure_requirements_propagate() {
        let mut reqs = ClosureRegionRequirements::new();
        reqs.propagate_region(0);
        reqs.propagate_region(1);
        reqs.propagate_region(0); // duplicate — should not add

        assert_eq!(reqs.propagate_regions.len(), 2);
    }

    // ========================================================================
    // Variance Tests
    // ========================================================================

    #[test]
    fn test_variance_compose_covariant() {
        let v = Variance::Covariant.compose(Variance::Covariant);
        assert_eq!(v, Variance::Covariant);
    }

    #[test]
    fn test_variance_compose_contravariant() {
        // Contravariant ∘ Contravariant = Covariant
        let v = Variance::Contravariant.compose(Variance::Contravariant);
        assert_eq!(v, Variance::Covariant);
    }

    #[test]
    fn test_variance_compose_invariant() {
        // Invariant ∘ anything = Invariant
        let v = Variance::Invariant.compose(Variance::Covariant);
        assert_eq!(v, Variance::Invariant);

        let v = Variance::Covariant.compose(Variance::Invariant);
        assert_eq!(v, Variance::Invariant);
    }

    #[test]
    fn test_variance_allows_le() {
        assert!(Variance::Covariant.allows_le());
        assert!(!Variance::Contravariant.allows_le());
        assert!(!Variance::Invariant.allows_le());
        assert!(!Variance::Bivariant.allows_le());
    }

    #[test]
    fn test_variance_allows_ge() {
        assert!(!Variance::Covariant.allows_ge());
        assert!(Variance::Contravariant.allows_ge());
        assert!(!Variance::Invariant.allows_ge());
        assert!(!Variance::Bivariant.allows_ge());
    }

    #[test]
    fn test_variance_library() {
        let lib = VarianceLibrary::new();
        assert_eq!(lib.get_variance("Ref", 0), Variance::Covariant);
        assert_eq!(lib.get_variance("RefMut", 0), Variance::Invariant);
        assert_eq!(lib.get_variance("Cell", 0), Variance::Invariant);
    }

    #[test]
    fn test_type_variance_overall() {
        let tv = TypeVariance::covariant();
        assert!(tv.allows_subtyping());

        let tv = TypeVariance::invariant();
        assert!(!tv.allows_subtyping());
    }
}
