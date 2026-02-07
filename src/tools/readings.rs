//! Readings Tool — Retrieve Measurements (compact NDJSON)

use crate::core::server::{MCPTool, ToolHandler, ToolRegistry};
use crate::engine::{Reading, TachymeterEngine};
use serde_json::Value;
use std::sync::{Arc, RwLock};

pub fn register(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    let tool = MCPTool {
        name: "get_readings".to_string(),
        description: "Get readings as NDJSON. Fields: s=service, t=timestamp, r=rate(T=P/t), \
                       ag=avg_gap_s, ng=min_gap_s, xg=max_gap_s, rs=stability(0-1), \
                       p=pings_in_window, w=window_s, P=period_s. Most recent first."
            .to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "service": { "type": "string", "description": "Filter by service (omit for all)" },
                "limit": { "type": "integer", "description": "Max readings (default:10)" }
            }
        }),
    };

    let handler: ToolHandler = Box::new(move |args: Value| -> Result<Value, String> {
        let eng = engine
            .read()
            .map_err(|e| format!("Lock: {}", e))?;

        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize)
            .unwrap_or(10);

        let readings = if let Some(service) = args.get("service").and_then(|v| v.as_str()) {
            eng.get_readings(service, Some(limit))
        } else {
            eng.get_all_readings(Some(limit))
        };

        let ndjson = Reading::compact_ndjson(&readings);
        Ok(serde_json::json!({ "n": readings.len(), "d": ndjson }))
    });

    registry.register(tool, handler);
}
