//! Ping Tool — The Tachymeter Tick

use crate::core::server::{MCPTool, ToolHandler, ToolRegistry};
use crate::engine::TachymeterEngine;
use serde_json::Value;
use std::sync::{Arc, RwLock};

pub fn register(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    let tool = MCPTool {
        name: "ping".to_string(),
        description: "Record a unit event. Optional channel for multiple streams per service \
                       (e.g., service=checkout-api, ch=requests → stored as checkout-api:requests)."
            .to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "service": { "type": "string", "description": "Service name" },
                "ch": { "type": "string", "description": "Channel (optional, e.g., requests, redis, webhooks)" }
            },
            "required": ["service"]
        }),
    };

    let handler: ToolHandler = Box::new(move |args: Value| -> Result<Value, String> {
        let service = args
            .get("service")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing: service".to_string())?;

        let key = match args.get("ch").and_then(|v| v.as_str()) {
            Some(ch) if !ch.is_empty() => format!("{}:{}", service, ch),
            _ => service.to_string(),
        };

        engine
            .write()
            .map_err(|e| format!("Lock: {}", e))?
            .ping(&key);

        Ok(serde_json::json!({ "ok": 1 }))
    });

    registry.register(tool, handler);
}
