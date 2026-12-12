pub mod arena_lowering;
pub mod diagnostics;
pub mod pipeline;
pub mod scratch;

pub use diagnostics::{
    assert_code_count, assert_diagnostic_codes, assert_error_at_line, assert_error_count,
    assert_no_diagnostics, assert_no_error_at_line, assert_no_errors, assert_no_ownership_errors,
    assert_no_type_errors, assert_only_diagnostics, assert_parser_error_count,
};
pub use pipeline::{run_pipeline, run_pipeline_on_file, PipelineResult};
