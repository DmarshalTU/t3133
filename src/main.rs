//! t3133 — Event Tempo Measurement System
//!
//! A tachymeter-inspired MCP server that measures the rhythm and rate of
//! events (API requests, transactions, etc.) using the formula T = P / t
//! where P is a configurable period and t is the inter-arrival time.
//!
//! Instead of counting events over time windows (like Prometheus), t3133
//! observes the gaps between individual events — like a chronograph on
//! a watch measures the time between laps.
//!
//! Environment Variables:
//! - SERVER_NAME: Name of the server (default: "t3133")
//! - SERVER_VERSION: Version string (default: "0.1.0")
//! - MCP_TRANSPORT_MODE: "stdio", "http", or "both" (default: "both")
//! - HOST: Bind address for HTTP mode (default: "0.0.0.0")
//! - PORT: Port number for HTTP mode (default: 3000)
//! - DATA_DIR: Directory for persistent vector store (default: "./data")

mod core;
mod engine;
mod storage;
mod tools;
mod ui;

use std::env;
use std::sync::{Arc, RwLock};

use crate::core::server;
use crate::engine::TachymeterEngine;
use crate::storage::VectorStore;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    // Load server metadata from environment variables with defaults
    let name = env::var("SERVER_NAME").unwrap_or_else(|_| "t3133".to_string());
    let version = env::var("SERVER_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
    let data_dir = env::var("DATA_DIR").unwrap_or_else(|_| "./data".to_string());

    // Create the persistent vector store
    let store = match VectorStore::new(&data_dir) {
        Ok(s) => {
            eprintln!("[t3133] Persistent storage enabled at {}", data_dir);
            Some(s)
        }
        Err(e) => {
            eprintln!("[t3133] Warning: persistent storage disabled: {}", e);
            None
        }
    };

    // Create the shared tachymeter engine with vector store
    let engine = Arc::new(RwLock::new(TachymeterEngine::new(store)));

    // Determine transport mode from environment variable
    let transport = env::var("MCP_TRANSPORT_MODE").unwrap_or_else(|_| "both".to_string());

    match transport.as_str() {
        "stdio" => server::run_server_stdio(name, version, engine).await,
        "http" => {
            let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
            let port = env::var("PORT")
                .unwrap_or_else(|_| "3000".to_string())
                .parse::<u16>()
                .unwrap_or(3000);
            server::run_server_http(name, version, host, port, engine).await
        }
        "both" => {
            let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
            let port = env::var("PORT")
                .unwrap_or_else(|_| "3000".to_string())
                .parse::<u16>()
                .unwrap_or(3000);

            let name_clone = name.clone();
            let version_clone = version.clone();
            let engine_clone = engine.clone();

            let stdio_handle = tokio::spawn(async move {
                if let Err(e) =
                    server::run_server_stdio(name_clone, version_clone, engine_clone).await
                {
                    eprintln!("STDIO server error: {}", e);
                }
            });

            let http_result = server::run_server_http(name, version, host, port, engine).await;
            stdio_handle.abort();
            http_result
        }
        _ => {
            eprintln!(
                "Error: Invalid transport mode '{}'. Must be 'stdio', 'http', or 'both'",
                transport
            );
            std::process::exit(1);
        }
    }
}
