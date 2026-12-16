// kind = "pass"
// stdout = "2\n10\n4\n5\n7\n8\n9\n11\n3\n"
// exit = 0
// ---
// An iterator adaptor as a *type*: rustc's `Map<Flatten<vec::IntoIter<Vec<u8>>>,
// fn(u8) -> T>`, `Cloned<slice::Iter<usize>>` and `Flatten<Iter<Vec<u8>>>` held in a
// struct field and in a local, stepped by `next()` and `next_back()` from both ends.
// `clap_builder`'s `Values<T>` is exactly this shape — a field of the first type,
// advanced one item at a time — which is why the three names have to be values, not
// just declarations: a name that resolves and then fails the first `next()` is a
// build that got one statement further.
//
// This build's iterator is the sequence a chain materialised, so each name resolves
// to the `Vec` of its items and the field is that vector's three words; `next` takes
// from the front of it and `next_back` from the end. The arms print the interleaved
// ends, so a walk that answered from one end twice, or in the order the source was
// written rather than rustc's, is a wrong number and not a silence.
use std::iter::{Cloned, Flatten, Map};

struct Bag<T> {
    iter: Map<Flatten<std::vec::IntoIter<Vec<u8>>>, fn(u8) -> T>,
    len: usize,
}

struct Ids<'a> {
    iter: Cloned<std::slice::Iter<'a, usize>>,
}

fn twice(b: u8) -> u32 {
    b as u32 * 2
}

fn main() {
    let src: Vec<Vec<u8>> = vec![vec![1, 2], vec![3, 4, 5]];
    let mut bag = Bag { iter: src.into_iter().flatten().map(twice), len: 5 };
    println!("{}", bag.iter.next().unwrap());
    println!("{}", bag.iter.next_back().unwrap());
    println!("{}", bag.iter.next().unwrap());
    println!("{}", bag.len);

    let mut ids = Ids { iter: [7usize, 8].iter().cloned() };
    println!("{}", ids.iter.next().unwrap());
    println!("{}", ids.iter.next_back().unwrap());

    let nested: Vec<Vec<u8>> = vec![vec![9], vec![10, 11]];
    let mut local = nested.iter().flatten();
    println!("{}", local.next().unwrap());
    println!("{}", local.next_back().unwrap());
    let flat: Vec<u8> = nested.iter().flatten().cloned().collect();
    println!("{}", flat.len());
}
