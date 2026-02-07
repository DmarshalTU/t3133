//! Utility Functions for Configuration and Environment Management
//!
//! This module provides functions for accessing environment variables.

/// Get environment variable value with a default fallback.
///
/// # Arguments
/// * `key` - Environment variable name to look up
/// * `default` - Default value to return if the environment variable is not set
///
/// # Returns
/// The environment variable value if set, otherwise the default value
pub fn get_env_var(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}
