//! Vector Store — Persistent Storage with Similarity Search
//!
//! Stores tachymeter readings as vectors on disk (JSONL) and enables
//! cosine similarity search to find patterns: "show me times when
//! the rhythm looked like this."
//!
//! Each reading becomes a vector:
//!   [rate, rhythm_stability, 1/avg_gap, pings_in_window]
//!
//! This is an embedded vector database — no external service needed.
//! JSONL for persistence, brute-force cosine similarity for search.
//! At 4 dimensions and thousands of readings, search is microseconds.

use crate::engine::Reading;
use std::io::{BufRead, Write};
use std::path::PathBuf;

/// A reading with its similarity score.
#[derive(Debug, Clone)]
pub struct SimilarReading {
    pub reading: Reading,
    pub similarity: f64,
}

/// Embedded vector store for tachymeter readings.
pub struct VectorStore {
    /// Directory where data files are stored
    data_dir: PathBuf,
}

impl VectorStore {
    /// Create a new vector store. Creates the data directory if needed.
    pub fn new(data_dir: &str) -> Result<Self, String> {
        let path = PathBuf::from(data_dir);
        std::fs::create_dir_all(&path).map_err(|e| format!("Failed to create data dir: {}", e))?;
        eprintln!("[t3133] Vector store initialized at {}", data_dir);
        Ok(Self { data_dir: path })
    }

    /// Persist a reading to the JSONL file (append-only).
    pub fn save_reading(&self, reading: &Reading) -> Result<(), String> {
        let path = self.data_dir.join("readings.jsonl");
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("Failed to open readings file: {}", e))?;
        let json = serde_json::to_string(reading).map_err(|e| e.to_string())?;
        writeln!(file, "{}", json).map_err(|e| format!("Failed to write reading: {}", e))?;
        Ok(())
    }

    /// Load all readings from the JSONL file.
    pub fn load_readings(&self) -> Vec<Reading> {
        let path = self.data_dir.join("readings.jsonl");
        let file = match std::fs::File::open(&path) {
            Ok(f) => f,
            Err(_) => return Vec::new(),
        };

        let reader = std::io::BufReader::new(file);
        let readings: Vec<Reading> = reader
            .lines()
            .map_while(Result::ok)
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| serde_json::from_str::<Reading>(&line).ok())
            .collect();

        eprintln!(
            "[t3133] Loaded {} readings from {}",
            readings.len(),
            path.display()
        );
        readings
    }

    /// Find readings most similar to a query vector.
    ///
    /// Uses cosine similarity to compare the query against all stored
    /// readings (optionally filtered by service). Returns top N matches
    /// sorted by similarity (1.0 = identical direction, 0.0 = orthogonal).
    pub fn find_similar(
        readings: &[Reading],
        service: Option<&str>,
        query: &ReadingVector,
        n: usize,
    ) -> Vec<SimilarReading> {
        let query_vec = query.as_slice();

        let mut scored: Vec<SimilarReading> = readings
            .iter()
            .filter(|r| service.is_none_or(|s| r.service == s))
            .map(|r| {
                let vec = ReadingVector::from_reading(r);
                let sim = cosine_similarity(query_vec, vec.as_slice());
                SimilarReading {
                    reading: r.clone(),
                    similarity: sim,
                }
            })
            .collect();

        // Sort by similarity descending (most similar first)
        scored.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(n);
        scored
    }
}

/// A reading represented as a vector for similarity search.
///
/// Dimensions:
///   [0] rate             — events per period (T = P/t)
///   [1] rhythm_stability — 0.0 to 1.0, scaled up
///   [2] frequency        — 1/avg_gap (higher = more frequent)
///   [3] volume           — pings in window
#[derive(Debug, Clone)]
pub struct ReadingVector {
    dims: [f64; 4],
}

impl ReadingVector {
    /// Convert a Reading into a vector for similarity search.
    pub fn from_reading(r: &Reading) -> Self {
        Self {
            dims: [
                r.rate,
                r.rhythm_stability * 10000.0, // Scale up to be comparable to rate
                if r.avg_gap_secs > 0.0 {
                    1.0 / r.avg_gap_secs * 1000.0 // Invert: smaller gap = higher frequency
                } else {
                    0.0
                },
                r.pings_in_window as f64,
            ],
        }
    }

    /// Create a query vector from raw parameters.
    pub fn from_params(rate: f64, stability: f64, avg_gap: f64, pings: u64) -> Self {
        Self {
            dims: [
                rate,
                stability * 10000.0,
                if avg_gap > 0.0 {
                    1.0 / avg_gap * 1000.0
                } else {
                    0.0
                },
                pings as f64,
            ],
        }
    }

    pub fn as_slice(&self) -> &[f64] {
        &self.dims
    }
}

/// Cosine similarity between two vectors.
/// Returns 1.0 for identical directions, 0.0 for orthogonal, -1.0 for opposite.
fn cosine_similarity(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let mag_a: f64 = a.iter().map(|x| x * x).sum::<f64>().sqrt();
    let mag_b: f64 = b.iter().map(|x| x * x).sum::<f64>().sqrt();
    if mag_a == 0.0 || mag_b == 0.0 {
        return 0.0;
    }
    dot / (mag_a * mag_b)
}
