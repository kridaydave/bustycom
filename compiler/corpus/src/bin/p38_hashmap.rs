// Hash maps: `new`, `insert` with the value it replaced, `get`, `get_mut`,
// `contains_key`, `remove`, `len`, `entry().or_insert()`, and iteration over
// `&map` and `map.iter()`. Every number printed here is order-independent: the
// table's own order is not rustc's, and no case may depend on it.
use std::collections::HashMap;

struct Counter {
    words: HashMap<&'static str, i64>,
    total: i64,
}

fn add(tally: &mut HashMap<&'static str, i64>, word: &'static str) {
    let slot = tally.entry(word);
    let count = slot.or_insert(0);
    *count = *count + 1;
}

fn main() {
    let mut counts: HashMap<&str, i64> = HashMap::new();
    println!("{} {}", counts.len(), counts.contains_key("alpha"));
    counts.insert("alpha", 1);
    counts.insert("beta", 2);
    counts.insert("gamma", 3);
    counts.insert("alpha", 10);
    println!("{} {}", counts.len(), *counts.get("alpha").unwrap_or(&0));
    println!("{} {}", counts.get("delta").is_none(), counts.contains_key("beta"));

    let mut fallback: i64 = 0;
    {
        let bumped = counts.get_mut("alpha");
        let slot = bumped.unwrap_or(&mut fallback);
        *slot = *slot + 5;
    }
    println!("{}", *counts.get("alpha").unwrap_or(&0));

    let removed = counts.remove("beta");
    println!("{} {}", removed.is_some(), removed.unwrap_or(0));
    println!("{} {}", counts.len(), counts.contains_key("beta"));

    let mut words: HashMap<&str, i64> = HashMap::new();
    add(&mut words, "the");
    add(&mut words, "quick");
    add(&mut words, "the");
    add(&mut words, "brown");
    add(&mut words, "the");
    println!("{} {}", words.len(), *words.get("the").unwrap_or(&0));
    println!("{}", *words.get("quick").unwrap_or(&0));
    let kept = words.entry("the");
    println!("{}", *kept.or_insert(0));
    let fresh = words.entry("fox");
    println!("{}", *fresh.or_insert(5));
    println!("{}", words.len());

    let mut sum = 0;
    let mut seen = 0;
    for (_k, v) in &words {
        sum = sum + *v;
        seen = seen + 1;
    }
    println!("{} {}", seen, sum);

    let mut walked = 0;
    for (_k, _v) in words.iter() {
        walked = walked + 1;
    }
    println!("{}", walked);

    let mut counter = Counter { words: HashMap::new(), total: 0 };
    counter.words.insert("x", 4);
    counter.words.insert("y", 6);
    let mut acc = 0;
    for (_k, v) in &counter.words {
        acc = acc + *v;
    }
    counter.total = acc;
    println!("{} {}", counter.words.len(), counter.total);

    let mut numbers: HashMap<i64, i64> = HashMap::new();
    let mut i: i64 = 0;
    while i < 200 {
        numbers.insert(i, i * i);
        i = i + 1;
    }
    let mut squares = 0;
    let zero: i64 = 0;
    let mut j: i64 = 0;
    while j < 200 {
        squares = squares + *numbers.get(&j).unwrap_or(&zero);
        j = j + 1;
    }
    println!("{} {}", numbers.len(), squares);
    let mut k: i64 = 0;
    while k < 200 {
        if k % 3 == 0 {
            numbers.remove(&k);
        }
        k = k + 1;
    }
    println!("{}", numbers.len());
    // Every lookup after the removals walks the tombstones those removals left, so a
    // table that lost an entry to one shows here rather than in a length.
    let mut survivors = 0;
    let mut removed_still_there = 0;
    let zero2: i64 = 0;
    let mut j: i64 = 0;
    while j < 200 {
        if j % 3 == 0 {
            if numbers.contains_key(&j) {
                removed_still_there = removed_still_there + 1;
            }
        } else {
            survivors = survivors + *numbers.get(&j).unwrap_or(&zero2);
        }
        j = j + 1;
    }
    println!("{} {}", removed_still_there, survivors);

    // A map behind a `Box` reaches its methods through the box, as rustc's
    // auto-deref does, and the box gives the table block back when it goes.
    let mut boxed: Box<HashMap<i64, i64>> = Box::new(HashMap::new());
    boxed.insert(7, 8);
    boxed.insert(9, 10);
    println!("{} {}", boxed.len(), *boxed.get(&7).unwrap_or(&zero2));
}
