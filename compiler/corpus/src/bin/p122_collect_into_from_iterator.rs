//! `collect()` into a collection that is not `Vec` or `String`: a local type
//! with its own `FromIterator` impl.
//!
//! `.collect()` used to materialise a `Vec` of the items wherever the position
//! named anything else, so `let bag: Bag = xs.into_iter().collect()` was
//! `expected Bag, found Vec<u64>`. rustc answers it with `Bag`'s `from_iter`
//! and the body that builds the bag, and this prints the length and the items
//! rustc prints for the same three collections.

struct Bag {
    items: Vec<u64>,
}

impl FromIterator<u64> for Bag {
    fn from_iter<I: IntoIterator<Item = u64>>(iter: I) -> Self {
        let mut items = Vec::new();
        for item in iter {
            items.push(item);
        }
        Bag { items }
    }
}

fn main() {
    let xs = vec![1u64, 2, 4];
    let from_vec: Bag = xs.into_iter().collect();
    println!("vec {}", from_vec.items.len());

    let from_range: Bag = (1..=4u64).collect();
    println!("range {} {} {}", from_range.items.len(), from_range.items[0], from_range.items[3]);

    let inferred = vec![7u64, 8].into_iter().collect::<Bag>();
    println!("inferred {} {} {}", inferred.items.len(), inferred.items[0], inferred.items[1]);
}
