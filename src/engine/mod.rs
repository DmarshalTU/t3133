//! Tachymeter Engine
//!
//! The core measurement engine that implements the tachymeter concept:
//! - Receives pings from services (ephemeral, like a watch ticking)
//! - Manages chronographs (scheduled measurement windows)
//! - Computes T = P / t readings during measurement windows
//! - Stores readings for historical analysis
//!
//! The engine holds no persistent state for pings — they flow through
//! like time on a watch face. Only chronograph readings are stored.
//!
//! Readings are persisted to a vector store (JSONL + cosine similarity)
//! so they survive pod restarts and enable pattern matching.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::storage::VectorStore;

// ──────────────────────────────────────────────
// Public types
// ──────────────────────────────────────────────

/// A single measurement reading produced by a chronograph window.
/// This is the output of T = P / t — the tachymeter formula.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Reading {
    /// Service that was measured
    pub service: String,
    /// Unix timestamp (seconds) when the reading was taken
    pub measured_at: u64,
    /// Duration of the measurement window in seconds
    pub window_secs: u64,
    /// Computed rate: T = P / avg_gap (units per period)
    pub rate: f64,
    /// Average inter-arrival time in seconds
    pub avg_gap_secs: f64,
    /// Minimum inter-arrival time observed
    pub min_gap_secs: f64,
    /// Maximum inter-arrival time observed
    pub max_gap_secs: f64,
    /// Rhythm stability: 0.0 (chaotic) to 1.0 (perfectly regular)
    pub rhythm_stability: f64,
    /// Number of pings received during the measurement window
    pub pings_in_window: u64,
    /// The period P used in T = P/t (e.g., 3600 for units-per-hour)
    pub period_secs: u64,
}

impl Reading {
    /// Compact single-line JSON with short field names for token efficiency.
    /// s=service, t=timestamp, r=rate, ag=avg_gap, ng=min_gap, xg=max_gap,
    /// rs=stability, p=pings, w=window, P=period
    pub fn compact(&self) -> String {
        format!(
            r#"{{"s":"{}","t":{},"r":{:.1},"ag":{:.4},"ng":{:.4},"xg":{:.4},"rs":{:.3},"p":{},"w":{},"P":{}}}"#,
            self.service,
            self.measured_at,
            self.rate,
            self.avg_gap_secs,
            self.min_gap_secs,
            self.max_gap_secs,
            self.rhythm_stability,
            self.pings_in_window,
            self.window_secs,
            self.period_secs,
        )
    }

    /// Convert a slice of readings to compact NDJSON.
    pub fn compact_ndjson(readings: &[&Reading]) -> String {
        readings
            .iter()
            .map(|r| r.compact())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Configuration for an active chronograph.
#[derive(Clone, Debug)]
pub struct ChronographConfig {
    /// Service being measured
    pub service: String,
    /// How long each measurement window lasts (seconds)
    pub window_secs: u64,
    /// How often to take a measurement, start-to-start (seconds)
    pub interval_secs: u64,
    /// Base period P for T = P/t formula (default 3600 = per hour)
    pub period_secs: u64,
    /// Cancellation flag — set to true to stop the background loop
    pub cancelled: Arc<AtomicBool>,
}

// ──────────────────────────────────────────────
// Internal types
// ──────────────────────────────────────────────

/// Running statistics for an active measurement window.
/// Uses O(1) memory regardless of ping volume during the window.
#[derive(Debug)]
struct WindowStats {
    /// Number of pings received in this window
    ping_count: u64,
    /// Timestamp of the last ping (for computing inter-arrival gaps)
    last_ping_at: Option<Instant>,
    /// Sum of all inter-arrival gaps (seconds)
    gap_sum: f64,
    /// Sum of squared gaps (for variance/stability calculation)
    gap_sum_sq: f64,
    /// Minimum gap observed
    gap_min: f64,
    /// Maximum gap observed
    gap_max: f64,
    /// Number of gaps recorded (= ping_count - 1)
    gap_count: u64,
}

impl WindowStats {
    fn new() -> Self {
        Self {
            ping_count: 0,
            last_ping_at: None,
            gap_sum: 0.0,
            gap_sum_sq: 0.0,
            gap_min: f64::MAX,
            gap_max: 0.0,
            gap_count: 0,
        }
    }

    fn record_ping(&mut self, now: Instant) {
        self.ping_count += 1;
        if let Some(last) = self.last_ping_at {
            let gap = now.duration_since(last).as_secs_f64();
            self.gap_sum += gap;
            self.gap_sum_sq += gap * gap;
            if gap < self.gap_min {
                self.gap_min = gap;
            }
            if gap > self.gap_max {
                self.gap_max = gap;
            }
            self.gap_count += 1;
        }
        self.last_ping_at = Some(now);
    }
}

/// Per-service state tracked by the engine.
#[derive(Debug)]
struct ServiceState {
    /// When the last ping was received
    last_ping: Instant,
    /// When the first ping was ever received (for uptime tracking)
    _first_seen: Instant,
}

// ──────────────────────────────────────────────
// Engine
// ──────────────────────────────────────────────

/// The core tachymeter engine.
///
/// Holds ephemeral ping state, active chronograph configs,
/// measurement windows, and stored readings.
pub struct TachymeterEngine {
    /// Per-service state: last ping time, first seen, etc.
    services: HashMap<String, ServiceState>,
    /// Active chronograph configurations (keyed by service name)
    chronographs: HashMap<String, ChronographConfig>,
    /// Active measurement windows collecting stats (keyed by service name)
    active_windows: HashMap<String, WindowStats>,
    /// Stored readings (results of completed measurement windows)
    readings: Vec<Reading>,
    /// Optional persistent vector store (JSONL + similarity search)
    store: Option<VectorStore>,
}

impl TachymeterEngine {
    /// Create a new engine. If a VectorStore is provided, loads historical
    /// readings from disk so they survive pod restarts.
    pub fn new(store: Option<VectorStore>) -> Self {
        let readings = match &store {
            Some(s) => s.load_readings(),
            None => Vec::new(),
        };

        Self {
            services: HashMap::new(),
            chronographs: HashMap::new(),
            active_windows: HashMap::new(),
            readings,
            store,
        }
    }

    /// Record a ping from a service.
    ///
    /// This is the "tick" of the tachymeter — a unit event happened.
    /// Updates the service's last-seen timestamp and feeds any active
    /// measurement window for this service.
    pub fn ping(&mut self, service: &str) {
        let now = Instant::now();

        // Update service state (always — this is ephemeral, just "last seen")
        self.services
            .entry(service.to_string())
            .and_modify(|s| s.last_ping = now)
            .or_insert(ServiceState {
                last_ping: now,
                _first_seen: now,
            });

        // If there's an active measurement window, feed it the ping
        if let Some(window) = self.active_windows.get_mut(service) {
            window.record_ping(now);
        }
    }

    /// Open a measurement window for a service.
    /// Pings received after this call will be recorded in the window stats.
    pub fn open_window(&mut self, service: &str) {
        self.active_windows
            .insert(service.to_string(), WindowStats::new());
    }

    /// Close a measurement window, compute the reading, and store it.
    ///
    /// Returns the computed reading, or None if no window was active.
    pub fn close_window(&mut self, service: &str, config: &ChronographConfig) -> Option<Reading> {
        let window = self.active_windows.remove(service)?;

        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let reading = if window.gap_count == 0 {
            // 0 or 1 pings — not enough inter-arrival data
            Reading {
                service: service.to_string(),
                measured_at: now_unix,
                window_secs: config.window_secs,
                rate: if window.ping_count == 1 {
                    // One ping in the window — we can estimate: 1 unit per window
                    config.period_secs as f64 / config.window_secs as f64
                } else {
                    0.0
                },
                avg_gap_secs: 0.0,
                min_gap_secs: 0.0,
                max_gap_secs: 0.0,
                rhythm_stability: 0.0,
                pings_in_window: window.ping_count,
                period_secs: config.period_secs,
            }
        } else {
            let avg_gap = window.gap_sum / window.gap_count as f64;
            let rate = if avg_gap > 0.0 {
                config.period_secs as f64 / avg_gap
            } else {
                0.0
            };

            // Compute rhythm stability via coefficient of variation (CV)
            // CV = std_dev / mean. Stability = 1 / (1 + CV).
            // Perfect regularity → CV = 0 → stability = 1.0
            // High variance → high CV → stability → 0.0
            let variance =
                (window.gap_sum_sq / window.gap_count as f64) - (avg_gap * avg_gap);
            let std_dev = if variance > 0.0 { variance.sqrt() } else { 0.0 };
            let cv = if avg_gap > 0.0 {
                std_dev / avg_gap
            } else {
                0.0
            };
            let stability = 1.0 / (1.0 + cv);

            Reading {
                service: service.to_string(),
                measured_at: now_unix,
                window_secs: config.window_secs,
                rate,
                avg_gap_secs: avg_gap,
                min_gap_secs: window.gap_min,
                max_gap_secs: window.gap_max,
                rhythm_stability: stability,
                pings_in_window: window.ping_count,
                period_secs: config.period_secs,
            }
        };

        // Persist to vector store (disk) if available
        if let Some(ref store) = self.store
            && let Err(e) = store.save_reading(&reading)
        {
            eprintln!("[t3133] Failed to persist reading: {}", e);
        }

        self.readings.push(reading.clone());
        Some(reading)
    }

    /// Get readings for a specific service, most recent first.
    pub fn get_readings(&self, service: &str, limit: Option<usize>) -> Vec<&Reading> {
        let mut readings: Vec<&Reading> =
            self.readings.iter().filter(|r| r.service == service).collect();
        readings.reverse();
        if let Some(n) = limit {
            readings.truncate(n);
        }
        readings
    }

    /// Get all readings across all services, most recent first.
    pub fn get_all_readings(&self, limit: Option<usize>) -> Vec<&Reading> {
        let mut readings: Vec<&Reading> = self.readings.iter().collect();
        readings.reverse();
        if let Some(n) = limit {
            readings.truncate(n);
        }
        readings
    }

    /// Register a chronograph config. If one already exists for this service,
    /// the old one is cancelled and replaced.
    pub fn register_chronograph(&mut self, config: ChronographConfig) {
        // Cancel any existing chronograph for this service
        if let Some(existing) = self.chronographs.get(&config.service) {
            existing.cancelled.store(true, Ordering::Relaxed);
        }
        self.chronographs.insert(config.service.clone(), config);
    }

    /// Stop and remove a chronograph for a service.
    /// Returns true if a chronograph was found and stopped.
    pub fn stop_chronograph(&mut self, service: &str) -> bool {
        if let Some(config) = self.chronographs.remove(service) {
            config.cancelled.store(true, Ordering::Relaxed);
            // Also clean up any in-progress measurement window
            self.active_windows.remove(service);
            true
        } else {
            false
        }
    }

    /// Compact NDJSON of services for token-efficient MCP responses.
    /// Legend: s=service, st=status, ago=secs_since_ping, chr=chronograph, msr=measuring
    pub fn compact_services(&self) -> String {
        let now = Instant::now();
        self.services
            .iter()
            .map(|(name, state)| {
                let ago = now.duration_since(state.last_ping).as_secs_f64();
                let st = if ago < 5.0 {
                    "active"
                } else if ago < 30.0 {
                    "quiet"
                } else {
                    "silent"
                };
                format!(
                    r#"{{"s":"{}","st":"{}","ago":{:.1},"chr":{},"msr":{}}}"#,
                    name,
                    st,
                    ago,
                    self.chronographs.contains_key(name),
                    self.active_windows.contains_key(name),
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Find readings similar to a given pattern using cosine similarity.
    ///
    /// This is the vector search capability — "show me times when
    /// the rhythm looked like this."
    pub fn find_similar(
        &self,
        service: Option<&str>,
        rate: f64,
        stability: f64,
        avg_gap: f64,
        pings: u64,
        n: usize,
    ) -> Vec<crate::storage::SimilarReading> {
        let query = crate::storage::ReadingVector::from_params(rate, stability, avg_gap, pings);
        VectorStore::find_similar(&self.readings, service, &query, n)
    }

    /// Generate dashboard data for the TV UI.
    ///
    /// Returns all services with their latest reading and recent rate history
    /// for sparkline charts.
    pub fn dashboard_data(&self) -> serde_json::Value {
        let now = Instant::now();
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let mut service_data: Vec<serde_json::Value> = self
            .services
            .iter()
            .map(|(name, state)| {
                let ago = now.duration_since(state.last_ping).as_secs_f64();
                let status = if ago < 5.0 {
                    "active"
                } else if ago < 30.0 {
                    "quiet"
                } else {
                    "silent"
                };

                let has_chronograph = self.chronographs.contains_key(name);
                let is_measuring = self.active_windows.contains_key(name);

                // Get latest reading
                let latest = self
                    .readings
                    .iter()
                    .rfind(|r| r.service == *name);

                // Get recent rates for sparkline (last 20 readings, chronological order)
                let recent_readings: Vec<&Reading> = self
                    .readings
                    .iter()
                    .filter(|r| r.service == *name)
                    .collect();
                let skip = if recent_readings.len() > 20 {
                    recent_readings.len() - 20
                } else {
                    0
                };
                let recent_rates: Vec<f64> =
                    recent_readings[skip..].iter().map(|r| r.rate).collect();

                serde_json::json!({
                    "name": name,
                    "status": status,
                    "last_ping_ago_secs": (ago * 100.0).round() / 100.0,
                    "has_chronograph": has_chronograph,
                    "is_measuring": is_measuring,
                    "latest_reading": latest.map(|r| serde_json::to_value(r).unwrap_or_default()),
                    "recent_rates": recent_rates,
                })
            })
            .collect();

        // Sort by name for stable ordering on the dashboard
        service_data.sort_by(|a, b| {
            a["name"]
                .as_str()
                .unwrap_or("")
                .cmp(b["name"].as_str().unwrap_or(""))
        });

        serde_json::json!({
            "services": service_data,
            "timestamp": now_unix,
            "total_readings": self.readings.len(),
        })
    }
}
