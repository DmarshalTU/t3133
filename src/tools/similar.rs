//! Similar Tool — Vector Similarity Search (compact NDJSON)

use crate::core::server::{MCPTool, ToolHandler, ToolRegistry};
use crate::engine::TachymeterEngine;
use serde_json::Value;
use std::sync::{Arc, RwLock};

pub fn register(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    let tool = MCPTool {
        name: "find_similar".to_string(),
        description: "Vector search: find readings with similar patterns via cosine similarity. \
                       Returns NDJSON with sim=similarity(0-1) + reading fields."
            .to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "service": { "type": "string", "description": "Filter by service (optional)" },
                "rate": { "type": "number", "description": "Target rate" },
                "stability": { "type": "number", "description": "Target stability (0-1)" },
                "avg_gap": { "type": "number", "description": "Target avg gap (seconds)" },
                "pings": { "type": "integer", "description": "Target pings in window" },
                "limit": { "type": "integer", "description": "Max results (default:5)" }
            },
            "required": ["rate", "stability", "avg_gap", "pings"]
        }),
    };

    let handler: ToolHandler = Box::new(move |args: Value| -> Result<Value, String> {
        let rate = args.get("rate").and_then(|v| v.as_f64())
            .ok_or_else(|| "Missing: rate".to_string())?;
        let stability = args.get("stability").and_then(|v| v.as_f64())
            .ok_or_else(|| "Missing: stability".to_string())?;
        let avg_gap = args.get("avg_gap").and_then(|v| v.as_f64())
            .ok_or_else(|| "Missing: avg_gap".to_string())?;
        let pings = args.get("pings").and_then(|v| v.as_u64())
            .ok_or_else(|| "Missing: pings".to_string())?;

        let service = args.get("service").and_then(|v| v.as_str());
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as usize;

        let eng = engine.read().map_err(|e| format!("Lock: {}", e))?;
        let results = eng.find_similar(service, rate, stability, avg_gap, pings, limit);

        // Compact NDJSON with similarity prepended
        let ndjson: String = results
            .iter()
            .map(|sr| {
                let r = &sr.reading;
                format!(
                    r#"{{"sim":{:.4},"s":"{}","t":{},"r":{:.1},"ag":{:.4},"rs":{:.3},"p":{}}}"#,
                    sr.similarity,
                    r.service,
                    r.measured_at,
                    r.rate,
                    r.avg_gap_secs,
                    r.rhythm_stability,
                    r.pings_in_window,
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        Ok(serde_json::json!({ "n": results.len(), "d": ndjson }))
    });

    registry.register(tool, handler);
}
