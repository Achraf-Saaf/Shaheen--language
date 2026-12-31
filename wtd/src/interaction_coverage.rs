//! Feature Interaction Coverage (Orthogonal Coverage)
//!
//! Tracks which pairs of language features have been tested together.
//! Most compiler bugs appear at feature boundaries, not inside single features.
//!
//! Metrics:
//!   Individual Features: X / Y
//!   Feature Interactions: Z / W
//!   Overall Interaction Coverage: Z/W %
//!   Weighted Coverage: sum(risk_weights_of_covered) / sum(total_risk_weights) %

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feature {
    Arrays,
    Generics,
    Traits,
    Ownership,
    Methods,
    Match,
    Enums,
    Structs,
    References,
    Closures,
    Borrow,
}

impl Feature {
    pub fn name(&self) -> &'static str {
        match self {
            Feature::Arrays => "Arrays",
            Feature::Generics => "Generics",
            Feature::Traits => "Traits",
            Feature::Ownership => "Ownership",
            Feature::Methods => "Methods",
            Feature::Match => "Match",
            Feature::Enums => "Enums",
            Feature::Structs => "Structs",
            Feature::References => "References",
            Feature::Closures => "Closures",
            Feature::Borrow => "Borrow",
        }
    }

    pub fn all() -> &'static [Feature] {
        &[
            Feature::Arrays,
            Feature::Generics,
            Feature::Traits,
            Feature::Ownership,
            Feature::Methods,
            Feature::Match,
            Feature::Enums,
            Feature::Structs,
            Feature::References,
            Feature::Closures,
            Feature::Borrow,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Risk {
    Critical,
    High,
    Medium,
    Low,
}

impl Risk {
    pub fn weight(&self) -> u32 {
        match self {
            Risk::Critical => 40,
            Risk::High => 20,
            Risk::Medium => 10,
            Risk::Low => 5,
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            Risk::Critical => "🔴",
            Risk::High => "🟠",
            Risk::Medium => "🟡",
            Risk::Low => "🟢",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Interaction {
    pub a: Feature,
    pub b: Feature,
}

impl Interaction {
    pub fn new(a: Feature, b: Feature) -> Self {
        if a as usize <= b as usize {
            Self { a, b }
        } else {
            Self { a: b, b: a }
        }
    }
}

#[derive(Debug, Clone)]
pub struct CoverageReport {
    pub individual_features: usize,
    pub total_features: usize,
    pub feature_interactions: usize,
    pub total_interactions: usize,
    pub interaction_coverage_percent: f64,
    pub weighted_coverage_percent: f64,
    pub missing_interactions: Vec<(Interaction, Risk)>,
    pub covered_interactions: Vec<(Interaction, Risk)>,
}

#[derive(Debug, Clone, Default)]
pub struct InteractionCoverageTracker {
    covered_interactions: HashSet<Interaction>,
    covered_features: HashSet<Feature>,
}

impl InteractionCoverageTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_interaction(&mut self, a: Feature, b: Feature) {
        let interaction = Interaction::new(a, b);
        self.covered_interactions.insert(interaction);
        self.covered_features.insert(a);
        self.covered_features.insert(b);
    }

    pub fn record_feature(&mut self, feature: Feature) {
        self.covered_features.insert(feature);
    }

    pub fn report(&self) -> CoverageReport {
        let all_features = Feature::all();
        let total_features = all_features.len();
        let individual_features = self.covered_features.len();

        let total_interactions = total_features * (total_features - 1) / 2;
        let feature_interactions = self.covered_interactions.len();

        let interaction_coverage_percent = if total_interactions > 0 {
            (feature_interactions as f64 / total_interactions as f64) * 100.0
        } else {
            0.0
        };

        let mut covered_weighted: u32 = 0;
        let mut total_weighted: u32 = 0;
        let mut covered_interactions: Vec<(Interaction, Risk)> = Vec::new();
        let mut missing_interactions: Vec<(Interaction, Risk)> = Vec::new();

        for i in 0..all_features.len() {
            for j in (i + 1)..all_features.len() {
                let interaction = Interaction::new(all_features[i], all_features[j]);
                let risk = interaction_risk(all_features[i], all_features[j]);
                total_weighted += risk.weight();
                if self.covered_interactions.contains(&interaction) {
                    covered_weighted += risk.weight();
                    covered_interactions.push((interaction, risk));
                } else {
                    missing_interactions.push((interaction, risk));
                }
            }
        }

        covered_interactions.sort_by(|a, b| {
            let ord_a = (a.0.a as usize, a.0.b as usize);
            let ord_b = (b.0.a as usize, b.0.b as usize);
            ord_a.cmp(&ord_b)
        });

        missing_interactions.sort_by(|a, b| {
            let ord_a = (a.0.a as usize, a.0.b as usize);
            let ord_b = (b.0.a as usize, b.0.b as usize);
            ord_a.cmp(&ord_b)
        });

        let weighted_coverage_percent = if total_weighted > 0 {
            (covered_weighted as f64 / total_weighted as f64) * 100.0
        } else {
            0.0
        };

        CoverageReport {
            individual_features,
            total_features,
            feature_interactions,
            total_interactions,
            interaction_coverage_percent,
            weighted_coverage_percent,
            missing_interactions,
            covered_interactions,
        }
    }

    pub fn print_report(&self) {
        let report = self.report();
        println!("=== Feature Interaction Coverage ===\n");
        println!(
            "Individual Features: {} / {}",
            report.individual_features, report.total_features
        );
        println!(
            "Feature Interactions: {} / {} ({:.1}%)",
            report.feature_interactions,
            report.total_interactions,
            report.interaction_coverage_percent
        );
        println!(
            "Weighted Coverage: {:.1}%\n",
            report.weighted_coverage_percent
        );

        if !report.covered_interactions.is_empty() {
            println!("--- Covered Interactions ---");
            for (interaction, risk) in &report.covered_interactions {
                println!(
                    "  {} {} + {}",
                    risk.symbol(),
                    interaction.a.name(),
                    interaction.b.name()
                );
            }
            println!();
        }

        if !report.missing_interactions.is_empty() {
            println!("--- Missing Interactions ---");
            for (interaction, risk) in &report.missing_interactions {
                println!(
                    "  {} {} + {}",
                    risk.symbol(),
                    interaction.a.name(),
                    interaction.b.name()
                );
            }
            println!();
        }
    }
}

#[derive(Debug, Clone)]
pub struct OrthogonalCoverageMatrix {
    pub features: Vec<Feature>,
    pub covered: HashMap<(Feature, Feature), bool>,
}

impl OrthogonalCoverageMatrix {
    pub fn new() -> Self {
        let features = Feature::all().to_vec();
        Self {
            features,
            covered: HashMap::new(),
        }
    }

    pub fn mark(&mut self, a: Feature, b: Feature) {
        self.covered.insert((a, b), true);
        self.covered.insert((b, a), true);
    }

    pub fn is_covered(&self, a: Feature, b: Feature) -> bool {
        self.covered.get(&(a, b)).copied().unwrap_or(false)
    }

    pub fn render(&self) -> String {
        let mut output = String::new();
        output.push_str("Feature A\tFeature B\tRisk\tStatus\n");

        for i in 0..self.features.len() {
            for j in (i + 1)..self.features.len() {
                let a = self.features[i];
                let b = self.features[j];
                let risk = interaction_risk(a, b);
                let status = if self.is_covered(a, b) { "✅" } else { "⏳" };
                output.push_str(&format!(
                    "{}\t{}\t{}\t{}\n",
                    a.name(),
                    b.name(),
                    risk.symbol(),
                    status
                ));
            }
        }

        output
    }
}

impl Default for OrthogonalCoverageMatrix {
    fn default() -> Self {
        Self::new()
    }
}

fn interaction_risk(a: Feature, b: Feature) -> Risk {
    match (a, b) {
        (Feature::Borrow, Feature::Ownership) => Risk::Critical,
        (Feature::Closures, Feature::Borrow) => Risk::Critical,
        (Feature::Closures, Feature::Ownership) => Risk::Critical,
        (Feature::Generics, Feature::Traits) => Risk::Critical,
        (Feature::Match, Feature::Enums) => Risk::Critical,
        (Feature::References, Feature::Ownership) => Risk::High,
        (Feature::Arrays, Feature::Ownership) => Risk::High,
        (Feature::Arrays, Feature::Traits) => Risk::High,
        (Feature::Traits, Feature::Methods) => Risk::High,
        (Feature::Generics, Feature::Methods) => Risk::High,
        (Feature::Generics, Feature::Ownership) => Risk::High,
        (Feature::Structs, Feature::Ownership) => Risk::High,
        (Feature::Arrays, Feature::Generics) => Risk::Medium,
        (Feature::Arrays, Feature::Methods) => Risk::Medium,
        (Feature::Arrays, Feature::Borrow) => Risk::Medium,
        (Feature::Arrays, Feature::References) => Risk::Medium,
        (Feature::Match, Feature::Structs) => Risk::Medium,
        (Feature::Enums, Feature::Ownership) => Risk::Medium,
        (Feature::Closures, Feature::References) => Risk::Medium,
        (Feature::Traits, Feature::Ownership) => Risk::Medium,
        _ => Risk::Low,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeatureGate {
    pub feature: Feature,
    pub required_interactions: Vec<(Feature, Risk)>,
    pub minimum_weighted_coverage: u32,
}

impl FeatureGate {
    pub fn new(feature: Feature) -> Self {
        Self {
            feature,
            required_interactions: Vec::new(),
            minimum_weighted_coverage: 100,
        }
    }

    pub fn require(mut self, other: Feature, risk: Risk) -> Self {
        self.required_interactions.push((other, risk));
        self
    }

    pub fn with_minimum_weighted_coverage(mut self, coverage: u32) -> Self {
        self.minimum_weighted_coverage = coverage;
        self
    }

    pub fn verify(&self, tracker: &InteractionCoverageTracker) -> Vec<String> {
        let mut errors = Vec::new();

        for (other, risk) in &self.required_interactions {
            let interaction = Interaction::new(self.feature, *other);
            if !tracker.covered_interactions.contains(&interaction) {
                errors.push(format!(
                    "FeatureGate '{}' requires interaction with '{}' ({:?}) to be covered",
                    self.feature.name(),
                    other.name(),
                    risk
                ));
            }
        }

        let report = tracker.report();
        if (report.weighted_coverage_percent as u32) < self.minimum_weighted_coverage {
            errors.push(format!(
                "FeatureGate '{}' requires minimum weighted coverage {:.1}%, got {:.1}%",
                self.feature.name(),
                self.minimum_weighted_coverage,
                report.weighted_coverage_percent
            ));
        }

        errors
    }
}

pub struct FeatureGateRegistry {
    gates: HashMap<Feature, FeatureGate>,
}

impl FeatureGateRegistry {
    pub fn new() -> Self {
        Self {
            gates: HashMap::new(),
        }
    }

    pub fn register(&mut self, gate: FeatureGate) {
        self.gates.insert(gate.feature, gate);
    }

    pub fn verify_all(&self, tracker: &InteractionCoverageTracker) -> Vec<String> {
        let mut errors = Vec::new();
        for gate in self.gates.values() {
            errors.extend(gate.verify(tracker));
        }
        errors
    }

    pub fn gate_for(&self, feature: Feature) -> Option<&FeatureGate> {
        self.gates.get(&feature)
    }
}

impl Default for FeatureGateRegistry {
    fn default() -> Self {
        Self::new()
    }
}

pub fn create_default_feature_gates() -> FeatureGateRegistry {
    let mut registry = FeatureGateRegistry::new();

    registry.register(
        FeatureGate::new(Feature::Borrow)
            .require(Feature::Ownership, Risk::Critical)
            .require(Feature::References, Risk::High)
            .with_minimum_weighted_coverage(100),
    );

    registry.register(
        FeatureGate::new(Feature::Closures)
            .require(Feature::Borrow, Risk::Critical)
            .require(Feature::Ownership, Risk::Critical)
            .require(Feature::References, Risk::Medium)
            .with_minimum_weighted_coverage(100),
    );

    registry.register(
        FeatureGate::new(Feature::Generics)
            .require(Feature::Traits, Risk::Critical)
            .require(Feature::Methods, Risk::High)
            .require(Feature::Ownership, Risk::High)
            .with_minimum_weighted_coverage(100),
    );

    registry.register(
        FeatureGate::new(Feature::Match)
            .require(Feature::Enums, Risk::Critical)
            .require(Feature::Structs, Risk::Medium)
            .with_minimum_weighted_coverage(100),
    );

    registry.register(
        FeatureGate::new(Feature::Arrays)
            .require(Feature::Ownership, Risk::High)
            .with_minimum_weighted_coverage(80),
    );

    registry.register(
        FeatureGate::new(Feature::Traits)
            .require(Feature::Methods, Risk::High)
            .require(Feature::Ownership, Risk::Medium)
            .with_minimum_weighted_coverage(80),
    );

    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interaction_tracking() {
        let mut tracker = InteractionCoverageTracker::new();
        tracker.record_interaction(Feature::Arrays, Feature::Generics);
        tracker.record_interaction(Feature::Arrays, Feature::Ownership);
        tracker.record_interaction(Feature::Traits, Feature::Methods);

        let report = tracker.report();
        assert_eq!(report.feature_interactions, 3);
        assert_eq!(report.total_interactions, 55);
        assert!((report.interaction_coverage_percent - 5.45).abs() < 0.01);
    }

    #[test]
    fn test_feature_recording() {
        let mut tracker = InteractionCoverageTracker::new();
        tracker.record_feature(Feature::Arrays);
        tracker.record_feature(Feature::Generics);

        let report = tracker.report();
        assert_eq!(report.individual_features, 2);
        assert_eq!(report.total_features, Feature::all().len());
    }

    #[test]
    fn test_missing_interactions() {
        let mut tracker = InteractionCoverageTracker::new();
        tracker.record_interaction(Feature::Arrays, Feature::Generics);

        let report = tracker.report();
        assert_eq!(report.missing_interactions.len(), 54);
        assert_eq!(report.covered_interactions.len(), 1);
    }

    #[test]
    fn test_matrix_rendering() {
        let mut matrix = OrthogonalCoverageMatrix::new();
        matrix.mark(Feature::Arrays, Feature::Generics);

        let output = matrix.render();
        assert!(output.contains("Arrays\tGenerics\t"));
        assert!(output.contains("Arrays\tTraits\t"));
    }

    #[test]
    fn test_weighted_coverage() {
        let mut tracker = InteractionCoverageTracker::new();
        tracker.record_interaction(Feature::Borrow, Feature::Ownership);
        tracker.record_interaction(Feature::Arrays, Feature::Generics);

        let report = tracker.report();
        assert!(report.weighted_coverage_percent > 0.0);
        assert!(report.weighted_coverage_percent < 100.0);
    }

    #[test]
    fn test_risk_levels() {
        assert_eq!(
            interaction_risk(Feature::Borrow, Feature::Ownership),
            Risk::Critical
        );
        assert_eq!(
            interaction_risk(Feature::Arrays, Feature::Generics),
            Risk::Medium
        );
        assert_eq!(
            interaction_risk(Feature::Arrays, Feature::Traits),
            Risk::High
        );
    }

    #[test]
    fn test_feature_gate_blocks_missing_critical_interaction() {
        let registry = create_default_feature_gates();
        let tracker = InteractionCoverageTracker::new();
        let errors = registry.verify_all(&tracker);
        assert!(
            !errors.is_empty(),
            "FeatureGate should block empty coverage"
        );
        assert!(errors
            .iter()
            .any(|e| e.contains("Borrow") && e.contains("Ownership")));
    }

    #[test]
    fn test_feature_gate_passes_when_covered() {
        let registry = create_default_feature_gates();
        let mut tracker = InteractionCoverageTracker::new();
        for i in 0..Feature::all().len() {
            for j in (i + 1)..Feature::all().len() {
                tracker.record_interaction(Feature::all()[i], Feature::all()[j]);
            }
        }
        let errors = registry.verify_all(&tracker);
        assert!(
            errors.is_empty(),
            "FeatureGate should pass with full coverage: {:?}",
            errors
        );
    }

    #[test]
    fn test_feature_gate_registry_has_all_features() {
        let registry = create_default_feature_gates();
        let features = registry.gates.keys().copied().collect::<Vec<_>>();
        assert!(features.contains(&Feature::Borrow));
        assert!(features.contains(&Feature::Closures));
        assert!(features.contains(&Feature::Generics));
        assert!(features.contains(&Feature::Match));
        assert!(features.contains(&Feature::Arrays));
        assert!(features.contains(&Feature::Traits));
    }
}
