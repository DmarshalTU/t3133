//! Chronograph Tools — Start/Stop Measurements

use crate::core::server::{MCPTool, ToolHandler, ToolRegistry};
use crate::engine::{ChronographConfig, TachymeterEngine};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub fn register(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    register_set(registry, engine.clone());
    register_stop(registry, engine);
}

fn register_set(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    let tool = MCPTool {
        name: "set_chronograph".to_string(),
        description: "Start measuring a service (or service:channel). Opens window_secs measurement every \
                       interval_secs, computing T=P/t. First reading starts immediately."
            .to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "service": { "type": "string", "description": "Service or service:channel to measure" },
                "window_secs": { "type": "integer", "description": "Window duration (default:60)" },
                "interval_secs": { "type": "integer", "description": "Cycle start-to-start (default:600)" },
                "period_secs": { "type": "integer", "description": "P in T=P/t. 3600=per-hr (default:3600)" }
            },
            "required": ["service"]
        }),
    };

    let engine_clone = engine.clone();

    let handler: ToolHandler = Box::new(move |args: Value| -> Result<Value, String> {
        let service = args
            .get("service")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing: service".to_string())?
            .to_string();

        let w = args.get("window_secs").and_then(|v| v.as_u64()).unwrap_or(60);
        let i = args.get("interval_secs").and_then(|v| v.as_u64()).unwrap_or(600);
        let p = args.get("period_secs").and_then(|v| v.as_u64()).unwrap_or(3600);

        if w == 0 { return Err("window_secs must be >0".to_string()); }
        if i == 0 { return Err("interval_secs must be >0".to_string()); }
        if w >= i { return Err(format!("window_secs({}) must be < interval_secs({})", w, i)); }

        let cancelled = Arc::new(AtomicBool::new(false));
        let config = ChronographConfig {
            service: service.clone(),
            window_secs: w,
            interval_secs: i,
            period_secs: p,
            cancelled: cancelled.clone(),
        };

        engine_clone
            .write()
            .map_err(|e| format!("Lock: {}", e))?
            .register_chronograph(config.clone());

        let engine_bg = engine_clone.clone();
        let config_bg = config.clone();
        tokio::runtime::Handle::current().spawn(async move {
            chronograph_loop(engine_bg, config_bg, cancelled).await;
        });

        // Compact response
        Ok(serde_json::json!({
            "ok": 1, "s": service, "w": w, "i": i, "P": p
        }))
    });

    registry.register(tool, handler);
}

fn register_stop(registry: &mut ToolRegistry, engine: Arc<RwLock<TachymeterEngine>>) {
    let tool = MCPTool {
        name: "stop_chronograph".to_string(),
        description: "Stop measuring a service (or service:channel). Pings continue, readings preserved."
            .to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "service": { "type": "string", "description": "Service or service:channel to stop" }
            },
            "required": ["service"]
        }),
    };

    let handler: ToolHandler = Box::new(move |args: Value| -> Result<Value, String> {
        let service = args
            .get("service")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing: service".to_string())?;

        let stopped = engine
            .write()
            .map_err(|e| format!("Lock: {}", e))?
            .stop_chronograph(service);

        if stopped {
            Ok(serde_json::json!({ "ok": 1, "s": service }))
        } else {
            Err(format!("No chronograph: {}", service))
        }
    });

    registry.register(tool, handler);
}

async fn chronograph_loop(
    engine: Arc<RwLock<TachymeterEngine>>,
    config: ChronographConfig,
    cancelled: Arc<AtomicBool>,
) {
    let service = config.service.clone();

    eprintln!(
        "[t3133] Chronograph started: {} ({}s/{}s)",
        service, config.window_secs, config.interval_secs
    );

    loop {
        if cancelled.load(Ordering::Relaxed) {
            eprintln!("[t3133] Chronograph stopped: {}", service);
            return;
        }

        // Open measurement window
        {
            let mut eng = match engine.write() {
                Ok(e) => e,
                Err(_) => return,
            };
            eng.open_window(&service);
        }

        // Wait for window
        for _ in 0..config.window_secs {
            if cancelled.load(Ordering::Relaxed) {
                if let Ok(mut eng) = engine.write() {
                    let _ = eng.close_window(&service, &config);
                }
                return;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }

        // Close window and store reading
        let reading = {
            let mut eng = match engine.write() {
                Ok(e) => e,
                Err(_) => continue,
            };
            eng.close_window(&service, &config)
        };

        if let Some(ref r) = reading {
            eprintln!(
                "[t3133] {} r={:.1} ag={:.3} rs={:.2} p={}",
                service, r.rate, r.avg_gap_secs, r.rhythm_stability, r.pings_in_window
            );
        }

        // Wait until next cycle
        let pause = config.interval_secs.saturating_sub(config.window_secs);
        for _ in 0..pause {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}
