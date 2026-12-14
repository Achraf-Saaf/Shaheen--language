//! Safe FFI Helpers
//!
//! This module provides safe wrappers around common FFI operations
//! to prevent common vulnerabilities like null pointer dereferences and memory leaks.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

/// Result type for FFI operations
pub type FfiResult<T> = Result<T, FfiError>;

/// FFI Error types
#[derive(Debug, Clone)]
pub enum FfiError {
    NullPointer(String),
    InvalidString(String),
    ConversionError(String),
}

impl std::fmt::Display for FfiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FfiError::NullPointer(context) => write!(f, "Null pointer in FFI: {}", context),
            FfiError::InvalidString(context) => write!(f, "Invalid string in FFI: {}", context),
            FfiError::ConversionError(context) => write!(f, "Conversion error in FFI: {}", context),
        }
    }
}

/// Safely convert a Rust string to a C string
/// Returns None if the string contains null bytes
pub fn to_cstring(s: &str) -> Option<CString> {
    CString::new(s).ok()
}

/// Safely convert a C string to a Rust string
/// Returns None if the pointer is null or conversion fails
pub fn from_cstring(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr).to_str().ok().map(|s| s.to_string()) }
}

/// Check if a pointer is null and return an error if it is
pub fn check_null<T>(ptr: *const T, context: &str) -> FfiResult<*const T> {
    if ptr.is_null() {
        Err(FfiError::NullPointer(context.to_string()))
    } else {
        Ok(ptr)
    }
}

/// Check if a mutable pointer is null and return an error if it is
pub fn check_null_mut<T>(ptr: *mut T, context: &str) -> FfiResult<*mut T> {
    if ptr.is_null() {
        Err(FfiError::NullPointer(context.to_string()))
    } else {
        Ok(ptr)
    }
}

/// Safely create a CString or panic with a descriptive message
/// Use this only when you're certain the string is valid
#[macro_export]
macro_rules! cstring_unchecked {
    ($s:expr) => {
        std::ffi::CString::new($s).expect(&format!("Invalid string for FFI: {}", $s))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_cstring() {
        let s = "hello";
        let c = to_cstring(s);
        assert!(c.is_some());

        let s_with_null = "hello\0world";
        let c = to_cstring(s_with_null);
        assert!(c.is_none());
    }

    #[test]
    fn test_from_cstring() {
        let s = "hello";
        let c = CString::new(s).unwrap();
        let result = from_cstring(c.as_ptr());
        assert_eq!(result, Some(s.to_string()));

        // Test null pointer
        let result = from_cstring(std::ptr::null());
        assert!(result.is_none());
    }

    #[test]
    fn test_check_null() {
        let ptr: *const i32 = std::ptr::null();
        let result = check_null(ptr, "test");
        assert!(result.is_err());

        let value = 42;
        let ptr = &value;
        let result = check_null(ptr, "test");
        assert!(result.is_ok());
    }
}
