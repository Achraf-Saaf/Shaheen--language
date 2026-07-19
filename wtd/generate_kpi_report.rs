// Generate initial Compiler Quality KPI report
use std::path::PathBuf;

fn main() {
    let kpi = shahin::CompilerKPI::new(1);
    
    // Generate markdown report
    let report = kpi.generate_report();
    println!("{}", report);
    
    // Save JSON report
    let json_path = PathBuf::from("compiler_kpi_week1.json");
    if let Err(e) = kpi.save(&json_path) {
        eprintln!("Failed to save KPI report: {}", e);
    } else {
        println!("\nKPI report saved to: {}", json_path.display());
    }
    
    // Save markdown report
    let md_path = PathBuf::from("compiler_kpi_week1.md");
    if let Err(e) = std::fs::write(&md_path, report) {
        eprintln!("Failed to save markdown report: {}", e);
    } else {
        println!("Markdown report saved to: {}", md_path.display());
    }
}
