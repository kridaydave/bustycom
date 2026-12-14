// kind = "pass"
// stdout = "present 16\npresent stored 16\nvacant 8\nvacant stored 8\nlen 2\ntext present 30\ntext vacant 50\ntext stored 30 50\n"
// exit = 0
// ---
// `HashMap`'s `entry(k).or_insert(v)`: on a key the table already holds the answer
// is the stored value, and on a key it does not hold the answer is the argument
// written in. The first half is the one a vacant-key case cannot see — a build that
// answered the argument would print `100` here, and one that wrote the argument
// through would leave the table holding `99` — so both halves print, the write is
// read back through the reference, and the table is read again afterwards.
//
// The second map keys on `&str`: a different key width and a different probe, and
// the same contract.
use std::collections::HashMap;

fn main() {
    let mut counts: HashMap<i64, i64> = HashMap::new();
    counts.insert(1, 15);

    {
        let slot = counts.entry(1).or_insert(99);
        *slot = *slot + 1;
        println!("present {}", *slot);
    }
    println!("present stored {}", *counts.get(&1).unwrap_or(&0));

    {
        let slot = counts.entry(2).or_insert(7);
        *slot = *slot + 1;
        println!("vacant {}", *slot);
    }
    println!("vacant stored {}", *counts.get(&2).unwrap_or(&0));
    println!("len {}", counts.len());

    let mut words: HashMap<&str, i64> = HashMap::new();
    words.insert("the", 3);
    {
        let slot = words.entry("the").or_insert(0);
        *slot = *slot * 10;
        println!("text present {}", *slot);
    }
    {
        let slot = words.entry("fox").or_insert(5);
        *slot = *slot * 10;
        println!("text vacant {}", *slot);
    }
    println!(
        "text stored {} {}",
        *words.get("the").unwrap_or(&0),
        *words.get("fox").unwrap_or(&0)
    );
}
