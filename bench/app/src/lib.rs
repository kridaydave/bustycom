//! A small but dependency-bearing Rust crate used to profile realistic
//! cargo check, cargo build, cargo test, cargo doc, and cargo clippy workflows.

use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One normalized event.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Event {
    pub id: u64,
    pub kind: String,
    pub score: f64,
    pub tags: Vec<String>,
}

impl Event {
    /// Build an event with a deterministic tag set.
    pub fn new(id: u64, kind: &str, score: f64) -> Self {
        Self {
            id,
            kind: kind.to_string(),
            score,
            tags: vec![
                format!("bucket-{}", id % 8),
                if score >= 0.5 { "high" } else { "low" }.to_string(),
            ],
        }
    }

    /// Weighted score used by the aggregation example.
    pub fn weighted(&self) -> f64 {
        self.score * (1.0 + self.tags.len() as f64 * 0.05)
    }
}

/// Replace repeated whitespace and strip control characters.
pub fn normalize(input: &str) -> Result<String> {
    let ws = Regex::new(r"\s+").context("compile whitespace regex")?;
    let ctrl = Regex::new(r"[\u{0000}-\u{001f}]").context("compile control regex")?;
    let text = ctrl.replace_all(input, " ");
    Ok(ws.replace_all(text.trim(), " ").into_owned())
}

/// Parse a JSON array of events.
pub fn parse_events(input: &str) -> Result<Vec<Event>> {
    let events: Vec<Event> = serde_json::from_str(input).context("parse events JSON")?;
    Ok(events)
}

/// Serialize events back to compact JSON.
pub fn encode_events(events: &[Event]) -> Result<String> {
    serde_json::to_string(events).context("encode events JSON")
}

/// Aggregate scores by kind.
pub fn by_kind(events: &[Event]) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for event in events {
        *out.entry(event.kind.clone()).or_insert(0.0) += event.weighted();
    }
    out
}

/// Return the n highest-weighted events.
pub fn top_n(events: &[Event], n: usize) -> Vec<&Event> {
    let mut refs: Vec<&Event> = events.iter().collect();
    refs.sort_by(|a, b| {
        b.weighted()
            .partial_cmp(&a.weighted())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    refs.truncate(n);
    refs
}

/// Count events that match a caller-supplied predicate.
pub fn count_where<F>(events: &[Event], predicate: F) -> usize
where
    F: Fn(&Event) -> bool,
{
    events.iter().filter(|event| predicate(event)).count()
}

/// Render a compact human-readable report.
pub fn report(events: &[Event]) -> String {
    let mut out = String::new();
    out.push_str(&format!("events={}\n", events.len()));
    for (kind, score) in by_kind(events) {
        out.push_str(&format!("{kind}: {score:.3}\n"));
    }
    for event in top_n(events, 3) {
        out.push_str(&format!(
            "top id={} score={:.3}\n",
            event.id,
            event.weighted()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Event> {
        (0..32)
            .map(|i| {
                Event::new(
                    i,
                    if i % 2 == 0 { "read" } else { "write" },
                    i as f64 / 31.0,
                )
            })
            .collect()
    }

    #[test]
    fn normalizes_whitespace() {
        assert_eq!(normalize("  a \n\t b  ").unwrap(), "a b");
    }

    #[test]
    fn round_trips_events() {
        let events = sample();
        let encoded = encode_events(&events).unwrap();
        let decoded = parse_events(&encoded).unwrap();
        assert_eq!(events, decoded);
    }

    #[test]
    fn aggregates_and_ranks() {
        let events = sample();
        assert_eq!(by_kind(&events).len(), 2);
        assert_eq!(top_n(&events, 3).len(), 3);
        assert!(count_where(&events, |e| e.score > 0.5) > 0);
    }
}
