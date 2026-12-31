use crate::modules::ModuleLoader;

#[test]
fn loads_core_module() {
    let m = ModuleLoader::load("core").expect("failed to load core module");
    assert_eq!(m.name(), "core");
}

#[test]
fn loads_utils_module() {
    let m = ModuleLoader::load("utils").expect("failed to load utils module");
    assert_eq!(m.name(), "utils");
}

#[test]
fn loads_network_module() {
    let m = ModuleLoader::load("network").expect("failed to load network module");
    assert_eq!(m.name(), "network");
}

#[test]
fn unknown_module_fails() {
    let res = ModuleLoader::load("unknown_module");
    assert!(res.is_err());
}

#[test]
fn loads_security_module() {
    let m = ModuleLoader::load("security").expect("failed to load security module");
    assert_eq!(m.name(), "security");
}

#[test]
fn loads_ai_module() {
    let m = ModuleLoader::load("ai").expect("failed to load ai module");
    assert_eq!(m.name(), "ai");
}

#[test]
fn loads_stdlib_module() {
    let m = ModuleLoader::load("stdlib").expect("failed to load stdlib module");
    assert_eq!(m.name(), "stdlib");
}
