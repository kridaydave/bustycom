//! A counter that lives in a library: the map, and every call the runtime's
//! entry points are reached through, are in this crate's objects.
use std::collections::HashMap;

pub fn count_words(first: &str, second: &str) -> usize {
    let mut counts: HashMap<&str, i64> = HashMap::new();
    let slot = counts.entry(first);
    let seen = slot.or_insert(0);
    *seen = *seen + 1;
    let slot = counts.entry(second);
    let seen = slot.or_insert(0);
    *seen = *seen + 1;
    let slot = counts.entry(first);
    let seen = slot.or_insert(0);
    *seen = *seen + 1;
    counts.len()
}

pub fn total(first: &str, second: &str) -> i64 {
    let mut counts: HashMap<&str, i64> = HashMap::new();
    let slot = counts.entry(first);
    let seen = slot.or_insert(0);
    *seen = *seen + 1;
    let slot = counts.entry(second);
    let seen = slot.or_insert(0);
    *seen = *seen + 1;
    let mut sum = 0;
    for (_k, v) in &counts {
        sum = sum + *v;
    }
    sum
}

pub fn by_key(first: &str, second: &str) -> i64 {
    let mut lengths: HashMap<&str, i64> = HashMap::new();
    lengths.insert(first, 1);
    lengths.insert(second, 2);
    let mut found = 0;
    found = found + *lengths.get(second).unwrap_or(&0);
    found
}
