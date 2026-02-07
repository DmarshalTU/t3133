//! Services Tool — List Pinging Services (compact NDJSON)

use crate::core::server::{MCPTool, ToolHandler, ToolRegistry};
use crate::engine::TachymeterEngine;
use serde_json::Value;
use std::sync::{Arc, RwLock};

pub fn register(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    let tool = MCPTool {
        name: "list_services".to_string(),
        description: "List pinging services as NDJSON. Fields: s=service, st=status(active/quiet/silent), \
                       ago=secs_since_ping, chr=has_chronograph, msr=is_measuring."
            .to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {}
        }),
    };

    let handler: ToolHandler = Box::new(move |_args: Value| -> Result<Value, String> {
        let eng = engine
            .read()
            .map_err(|e| format!("Lock: {}", e))?;

        let ndjson = eng.compact_services();
        Ok(serde_json::json!({ "text": ndjson }))
    });

    registry.register(tool, handler);
}
