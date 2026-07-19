pub struct StdlibModule;

impl super::ShahinModule for StdlibModule {
    fn name(&self) -> &str {
        "stdlib"
    }
}

impl StdlibModule {
    // Simple API: native println bridge to runtime
    pub fn println(&self, s: &str) {
        crate::stdlib_runtime::stdlib_println(s);
    }

    // Read entire file to string
    pub fn read_to_string(&self, path: &str) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }

    // Write string to file
    pub fn write_string(&self, path: &str, content: &str) -> Result<(), String> {
        std::fs::write(path, content).map_err(|e| e.to_string())
    }
}
