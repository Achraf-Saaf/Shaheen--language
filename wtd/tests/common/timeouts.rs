//! Generous wall-clock bounds for test subprocesses.
//!
//! Several tests compile and run the real compiler binary. On a busy machine
//! (parallel test binaries, other builds, CI runners) a fixed 15s/60s/120s
//! bound turns slow-but-correct runs into false failures. These defaults are
//! deliberately large; a wedged toolchain still cannot hang the suite forever.
//!
//! Overrides:
//! * `SHAHIN_TEST_COMPILE_TIMEOUT_SECS` — bound for one compiler invocation
//!   (also used by tests whose compiler call includes compiling/running the
//!   produced program).
//! * `SHAHIN_TEST_RUN_TIMEOUT_SECS` — bound for one produced program.
//!
//! Values must be positive integers (seconds). Invalid or zero values fall
//! back to the default.

#![allow(dead_code)]

use std::time::Duration;

pub const COMPILE_TIMEOUT_ENV: &str = "SHAHIN_TEST_COMPILE_TIMEOUT_SECS";
pub const RUN_TIMEOUT_ENV: &str = "SHAHIN_TEST_RUN_TIMEOUT_SECS";

/// 15 minutes: a full compile under heavy parallel load still fits easily.
pub const DEFAULT_COMPILE_TIMEOUT_SECS: u64 = 900;

/// 5 minutes: produced programs are short, but startup under load can be slow.
pub const DEFAULT_RUN_TIMEOUT_SECS: u64 = 300;

/// Lower floors. The regression test below fails if a default is lowered below
/// these, because the 15s/60s/120s bounds caused intermittent false failures.
pub const MIN_COMPILE_TIMEOUT_SECS: u64 = 600;
pub const MIN_RUN_TIMEOUT_SECS: u64 = 120;

fn resolve(value: Option<&str>, default_secs: u64) -> Duration {
    let secs = value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(default_secs);
    Duration::from_secs(secs)
}

/// Bound for one compiler invocation.
pub fn compile_timeout() -> Duration {
    resolve(
        std::env::var(COMPILE_TIMEOUT_ENV).ok().as_deref(),
        DEFAULT_COMPILE_TIMEOUT_SECS,
    )
}

/// Bound for one produced program.
pub fn run_timeout() -> Duration {
    resolve(
        std::env::var(RUN_TIMEOUT_ENV).ok().as_deref(),
        DEFAULT_RUN_TIMEOUT_SECS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn default_bounds_are_load_tolerant() {
        assert!(
            DEFAULT_COMPILE_TIMEOUT_SECS >= MIN_COMPILE_TIMEOUT_SECS,
            "compile timeout default regressed below the load-tolerant floor"
        );
        assert!(
            DEFAULT_RUN_TIMEOUT_SECS >= MIN_RUN_TIMEOUT_SECS,
            "run timeout default regressed below the load-tolerant floor"
        );
    }

    #[test]
    fn env_override_requires_a_positive_integer() {
        assert_eq!(resolve(Some("42"), 900), Duration::from_secs(42));
        assert_eq!(resolve(Some(" 42 "), 900), Duration::from_secs(42));
        assert_eq!(resolve(Some("0"), 900), Duration::from_secs(900));
        assert_eq!(resolve(Some("-1"), 900), Duration::from_secs(900));
        assert_eq!(resolve(Some("abc"), 900), Duration::from_secs(900));
        assert_eq!(resolve(None, 900), Duration::from_secs(900));
    }
}
