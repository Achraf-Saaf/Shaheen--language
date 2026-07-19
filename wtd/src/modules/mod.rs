pub mod ai;
pub mod core;
pub mod network;
pub mod security;
pub mod stdlib;
pub mod utils;

pub use ai::AiModule;
pub use core::CoreModule;
pub use network::NetworkModule;
pub use security::SecurityModule;
pub use stdlib::StdlibModule;
pub use utils::UtilsModule;

pub trait ShahinModule {
    fn name(&self) -> &str;
}

pub struct ModuleLoader;
impl ModuleLoader {
    pub fn load(name: &str) -> Result<Box<dyn ShahinModule>, String> {
        match name {
            "core" => Ok(Box::new(CoreModule {})),
            "utils" => Ok(Box::new(UtilsModule {})),
            "network" => Ok(Box::new(NetworkModule {})),
            "security" => Ok(Box::new(SecurityModule {})),
            "ai" => Ok(Box::new(AiModule {})),
            "stdlib" => Ok(Box::new(StdlibModule {})),
            _ => Err(format!("Unknown module: {}", name)),
        }
    }
}
