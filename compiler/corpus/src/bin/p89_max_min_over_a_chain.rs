// `Iterator::max` and `Iterator::min` — clap_builder's
// `self.get_keymap().keys().filter_map(..).max().unwrap_or(0)`
// (`src/builder/command.rs:4455`). Both are consumers over the same loop the other
// reductions use, and the two things a hand-written loop gets wrong are pinned here:
// an empty chain answers `None`, and a tie is broken rustc's way — `max` keeps the
// **last** maximal element and `min` the **first** minimal one, which is visible only
// as *which* element comes back, so each is compared by address.

fn main() {
    // The shape the crate writes: a value chain, a `filter_map` above it, and a
    // default for a chain that yields nothing.
    let v = vec![3u32, 1u32, 4u32];
    let highest = v.iter().filter_map(|x| if *x > 1 { Some(*x) } else { None }).max().unwrap_or(0);
    println!("{}", highest);

    // An empty chain is `None`, and the default is what the caller sees.
    let none: Vec<u32> = Vec::new();
    if none.iter().max().is_none() {
        println!("none {}", none.iter().max().unwrap_or(&0));
    }

    // Ties: `max` answers the last `3` and `min` the first `1`.
    let tied = vec![1u32, 3, 3, 2];
    let hi = tied.iter().max().unwrap();
    let lo = tied.iter().min().unwrap();
    println!("{} {} {}", hi, lo, (hi as *const u32 as usize) == (&tied[2] as *const u32 as usize));
    println!("{}", (lo as *const u32 as usize) == (&tied[0] as *const u32 as usize));

    // A vector taken by value hands its elements, not their addresses.
    let owned = vec![5i64, 9, 2];
    println!("{:?}", owned.into_iter().max());
    let owned = vec![5i64, 9, 2];
    println!("{}", owned.into_iter().min().unwrap());

    // Adapters above the consumer: a value per item, and the comparison made on
    // the value rather than on where it sits.
    let mapped = vec![1i32, 2, 3];
    println!("{}", mapped.iter().map(|n| *n * 10).max().unwrap());
    let filtered = vec![5i64, 9, 2];
    println!("{}", filtered.iter().filter(|x| **x > 3).min().unwrap());

    // Text is ordered by its bytes: a chain over `&str` must not come back in
    // address order, and an owned `String` compares as its text.
    let words = vec!["pear", "apple", "plum"];
    println!("{} {}", words.iter().min().unwrap(), words.iter().max().unwrap());
    println!("{}", words.iter().copied().min().unwrap());
    let owned_words = vec![String::from("pear"), String::from("apple")];
    println!("{}", owned_words.iter().max().unwrap());

    // A `char` and a `bool` are ordered too, and a `&u32` element is ordered
    // through its pointee.
    let chars = vec!['b', 'q', 'a'];
    println!("{:?}", chars.into_iter().max());
    let flags = vec![true, false, false];
    println!("{:?}", flags.into_iter().max());
    let a = 3u32;
    let b = 1u32;
    let refs = vec![&a, &b];
    println!("{}", refs.iter().min().unwrap());
}
