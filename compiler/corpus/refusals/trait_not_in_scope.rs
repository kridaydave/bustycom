use std::collections::hash_map::DefaultHasher;
use std::hash::Hash;

fn main() {
    let mut state = DefaultHasher::new();
    "abc".hash(&mut state);
    println!("{}", state.finish());
}
