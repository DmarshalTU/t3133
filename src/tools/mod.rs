//! Tools Module
//!
//! This module contains all MCP tool implementations for the tachymeter.
//! Each tool is a separate module that exports a `register` function
//! to add the tool to the registry during server initialization.

pub mod ping;
pub mod chronograph;
pub mod services;
pub mod readings;
pub mod similar;
