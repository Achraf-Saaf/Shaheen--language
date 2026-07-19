// Compiler Control Center
// Single unified dashboard for all compiler metrics and controls

use std::collections::HashMap;

/// Compiler Control Center - Unified dashboard for all compiler metrics
#[derive(Debug, Clone)]
pub struct CompilerControlCenter {
    /// Overall compiler health score
    pub health: HealthMetrics,
    
    /// Reliability metrics
    pub reliability: ReliabilityMetrics,
    
    /// Certification metrics
    pub certification: CertificationMetrics,
    
    /// Determinism metrics
    pub determinism: DeterminismMetrics,
    
    /// Invariant health metrics
    pub invariant_health: InvariantHealthMetrics,
    
    /// Debt metrics
    pub debt: DebtMetrics,
    
    /// ICE metrics
    pub ice: ICEMetrics,
}

/// Overall compiler health
#[derive(Debug, Clone)]
pub struct HealthMetrics {
    pub overall_score: f64,
    pub lexer_health: f64,
    pub parser_health: f64,
    pub semantic_health: f64,
    pub mir_health: f64,
    pub llvm_health: f64,
}

/// Reliability metrics
#[derive(Debug, Clone)]
pub struct ReliabilityMetrics {
    pub overall_score: f64,
    pub compiler_crashes: usize,  // Budget: 0
    pub wrong_llvm: usize,        // Budget: 0
    pub wrong_mir: usize,         // Budget: 0
    pub wrong_ast: usize,         // Budget: 0
    pub wrong_diagnostics: usize, // Budget: 0
    pub performance_regression: usize, // Budget: 0
}

/// Certification metrics
#[derive(Debug, Clone)]
pub struct CertificationMetrics {
    pub overall_score: f64,
    pub features_certified: usize,
    pub total_features: usize,
    pub certification_percentage: f64,
}

/// Determinism metrics
#[derive(Debug, Clone)]
pub struct DeterminismMetrics {
    pub overall_score: f64,
    pub deterministic_compilations: usize,
    pub total_compilations: usize,
    pub determinism_percentage: f64,
}

/// Invariant health metrics
#[derive(Debug, Clone)]
pub struct InvariantHealthMetrics {
    pub overall_score: f64,
    pub invariants: HashMap<String, InvariantStatus>,
}

/// Status of a specific invariant
#[derive(Debug, Clone)]
pub struct InvariantStatus {
    pub code: String,           // e.g., "INV-S1"
    pub name: String,           // e.g., "Type Resolution"
    pub status: InvariantStatusLevel,
    pub violations: usize,
    pub related_ice: Vec<String>,
    pub certification: f64,
    pub last_failure: Option<String>, // ISO 8601 date
    pub affected_features: Vec<String>,
}

/// Invariant status level
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvariantStatusLevel {
    Healthy,
    Warning,
    Critical,
}

/// Debt metrics
#[derive(Debug, Clone)]
pub struct DebtMetrics {
    pub architecture_debt: usize,
    pub technical_debt: usize,
}

/// ICE metrics
#[derive(Debug, Clone)]
pub struct ICEMetrics {
    pub reachable_ice: usize,
    pub internal_ice: usize,
    pub total_ice: usize,
    pub p0_count: usize,
    pub p1_count: usize,
    pub p2_count: usize,
    pub p3_count: usize,
    pub p4_count: usize,
}

impl CompilerControlCenter {
    pub fn new() -> Self {
        CompilerControlCenter {
            health: HealthMetrics {
                overall_score: 92.0,
                lexer_health: 100.0,
                parser_health: 98.0,
                semantic_health: 76.0,
                mir_health: 91.0,
                llvm_health: 94.0,
            },
            reliability: ReliabilityMetrics {
                overall_score: 84.0,
                compiler_crashes: 0,
                wrong_llvm: 0,
                wrong_mir: 0,
                wrong_ast: 0,
                wrong_diagnostics: 0,
                performance_regression: 0,
            },
            certification: CertificationMetrics {
                overall_score: 31.0,
                features_certified: 7,
                total_features: 26,
                certification_percentage: 26.9,
            },
            determinism: DeterminismMetrics {
                overall_score: 100.0,
                deterministic_compilations: 1000,
                total_compilations: 1000,
                determinism_percentage: 100.0,
            },
            invariant_health: InvariantHealthMetrics {
                overall_score: 78.0,
                invariants: HashMap::new(),
            },
            debt: DebtMetrics {
                architecture_debt: 41,
                technical_debt: 73,
            },
            ice: ICEMetrics {
                reachable_ice: 11,
                internal_ice: 35,
                total_ice: 46,
                p0_count: 8,
                p1_count: 12,
                p2_count: 15,
                p3_count: 8,
                p4_count: 3,
            },
        }
    }
    
    /// Add or update an invariant status
    pub fn update_invariant(&mut self, code: String, status: InvariantStatus) {
        self.invariant_health.invariants.insert(code, status);
    }
    
    /// Get detailed view of a specific invariant
    pub fn get_invariant_detail(&self, code: &str) -> Option<&InvariantStatus> {
        self.invariant_health.invariants.get(code)
    }
    
    /// Generate HTML report for the control center
    pub fn generate_html_report(&self) -> String {
        format!(
            r#"
<!DOCTYPE html>
<html lang="ar" dir="rtl">
<head>
    <meta charset="UTF-8">
    <title>Compiler Control Center - Shahin</title>
    <style>
        body {{ font-family: 'Segoe UI', Tahoma, Geneva, Verdana, sans-serif; margin: 20px; background: #f5f5f5; }}
        .container {{ max-width: 1200px; margin: 0 auto; background: white; padding: 20px; border-radius: 10px; box-shadow: 0 2px 10px rgba(0,0,0,0.1); }}
        h1 {{ color: #2c3e50; border-bottom: 3px solid #3498db; padding-bottom: 10px; }}
        .metrics-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(250px, 1fr)); gap: 20px; margin: 20px 0; }}
        .metric-card {{ background: #ecf0f1; padding: 20px; border-radius: 8px; border-left: 4px solid #3498db; }}
        .metric-card.critical {{ border-left-color: #e74c3c; }}
        .metric-card.warning {{ border-left-color: #f39c12; }}
        .metric-card.success {{ border-left-color: #27ae60; }}
        .metric-title {{ font-weight: bold; color: #2c3e50; margin-bottom: 10px; }}
        .metric-value {{ font-size: 2em; font-weight: bold; color: #3498db; }}
        .metric-subtitle {{ color: #7f8c8d; font-size: 0.9em; }}
        .section {{ margin: 30px 0; }}
        .section-title {{ color: #2c3e50; font-size: 1.5em; margin-bottom: 15px; }}
        table {{ width: 100%; border-collapse: collapse; margin: 10px 0; }}
        th, td {{ padding: 12px; text-align: right; border-bottom: 1px solid #ddd; }}
        th {{ background: #3498db; color: white; }}
        tr:hover {{ background: #f5f5f5; }}
        .status-healthy {{ color: #27ae60; font-weight: bold; }}
        .status-warning {{ color: #f39c12; font-weight: bold; }}
        .status-critical {{ color: #e74c3c; font-weight: bold; }}
    </style>
</head>
<body>
    <div class="container">
        <h1>Compiler Control Center - شاهين</h1>
        
        <div class="metrics-grid">
            <div class="metric-card success">
                <div class="metric-title">Health</div>
                <div class="metric-value">{:.0}%</div>
                <div class="metric-subtitle">Overall compiler health</div>
            </div>
            <div class="metric-card warning">
                <div class="metric-title">Reliability</div>
                <div class="metric-value">{:.0}%</div>
                <div class="metric-subtitle">Crashes: {}, Wrong LLVM: {}, Wrong Diagnostics: {}</div>
            </div>
            <div class="metric-card critical">
                <div class="metric-title">Certification</div>
                <div class="metric-value">{:.0}%</div>
                <div class="metric-subtitle">{}/{} features certified</div>
            </div>
            <div class="metric-card success">
                <div class="metric-title">Determinism</div>
                <div class="metric-value">{:.0}%</div>
                <div class="metric-subtitle">{}/{} compilations deterministic</div>
            </div>
            <div class="metric-card warning">
                <div class="metric-title">Invariant Health</div>
                <div class="metric-value">{:.0}%</div>
                <div class="metric-subtitle">{} invariants tracked</div>
            </div>
            <div class="metric-card critical">
                <div class="metric-title">Architecture Debt</div>
                <div class="metric-value">{}</div>
                <div class="metric-subtitle">Technical Debt: {}</div>
            </div>
            <div class="metric-card critical">
                <div class="metric-title">Reachable ICE</div>
                <div class="metric-value">{}</div>
                <div class="metric-subtitle">Internal ICE: {} (Total: {})</div>
            </div>
        </div>
        
        <div class="section">
            <h2 class="section-title">Stage Health Breakdown</h2>
            <table>
                <tr>
                    <th>Stage</th>
                    <th>Health</th>
                    <th>Status</th>
                </tr>
                <tr>
                    <td>Lexer</td>
                    <td>{:.0}%</td>
                    <td class="status-healthy">Healthy</td>
                </tr>
                <tr>
                    <td>Parser</td>
                    <td>{:.0}%</td>
                    <td class="status-healthy">Healthy</td>
                </tr>
                <tr>
                    <td>Semantic</td>
                    <td>{:.0}%</td>
                    <td class="status-warning">Warning</td>
                </tr>
                <tr>
                    <td>MIR</td>
                    <td>{:.0}%</td>
                    <td class="status-healthy">Healthy</td>
                </tr>
                <tr>
                    <td>LLVM</td>
                    <td>{:.0}%</td>
                    <td class="status-healthy">Healthy</td>
                </tr>
            </table>
        </div>
        
        <div class="section">
            <h2 class="section-title">ICE Severity Breakdown</h2>
            <table>
                <tr>
                    <th>Severity</th>
                    <th>Count</th>
                    <th>Percentage</th>
                </tr>
                <tr>
                    <td>P0 (Critical)</td>
                    <td>{}</td>
                    <td>{:.0}%</td>
                </tr>
                <tr>
                    <td>P1 (High)</td>
                    <td>{}</td>
                    <td>{:.0}%</td>
                </tr>
                <tr>
                    <td>P2 (Medium)</td>
                    <td>{}</td>
                    <td>{:.0}%</td>
                </tr>
                <tr>
                    <td>P3 (Low)</td>
                    <td>{}</td>
                    <td>{:.0}%</td>
                </tr>
                <tr>
                    <td>P4 (Developer)</td>
                    <td>{}</td>
                    <td>{:.0}%</td>
                </tr>
            </table>
        </div>
    </div>
</body>
</html>
            "#,
            self.health.overall_score,
            self.reliability.overall_score,
            self.reliability.compiler_crashes,
            self.reliability.wrong_llvm,
            self.reliability.wrong_diagnostics,
            self.certification.overall_score,
            self.certification.features_certified,
            self.certification.total_features,
            self.determinism.overall_score,
            self.determinism.deterministic_compilations,
            self.determinism.total_compilations,
            self.invariant_health.overall_score,
            self.invariant_health.invariants.len(),
            self.debt.architecture_debt,
            self.debt.technical_debt,
            self.ice.reachable_ice,
            self.ice.internal_ice,
            self.ice.total_ice,
            self.health.lexer_health,
            self.health.parser_health,
            self.health.semantic_health,
            self.health.mir_health,
            self.health.llvm_health,
            self.ice.p0_count,
            (self.ice.p0_count as f64 / self.ice.total_ice as f64) * 100.0,
            self.ice.p1_count,
            (self.ice.p1_count as f64 / self.ice.total_ice as f64) * 100.0,
            self.ice.p2_count,
            (self.ice.p2_count as f64 / self.ice.total_ice as f64) * 100.0,
            self.ice.p3_count,
            (self.ice.p3_count as f64 / self.ice.total_ice as f64) * 100.0,
            self.ice.p4_count,
            (self.ice.p4_count as f64 / self.ice.total_ice as f64) * 100.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compiler_control_center_creation() {
        let ccc = CompilerControlCenter::new();
        assert_eq!(ccc.health.overall_score, 92.0);
        assert_eq!(ccc.reliability.compiler_crashes, 0);
        assert_eq!(ccc.ice.total_ice, 46);
    }

    #[test]
    fn test_invariant_update() {
        let mut ccc = CompilerControlCenter::new();
        let status = InvariantStatus {
            code: "INV-S1".to_string(),
            name: "Type Resolution".to_string(),
            status: InvariantStatusLevel::Healthy,
            violations: 0,
            related_ice: vec!["ICE-001".to_string()],
            certification: 100.0,
            last_failure: None,
            affected_features: vec![],
        };
        
        ccc.update_invariant("INV-S1".to_string(), status);
        assert!(ccc.get_invariant_detail("INV-S1").is_some());
    }

    #[test]
    fn test_html_report_generation() {
        let ccc = CompilerControlCenter::new();
        let html = ccc.generate_html_report();
        assert!(html.contains("Compiler Control Center"));
        assert!(html.contains("Health"));
        assert!(html.contains("Reliability"));
    }
}
