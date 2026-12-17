// kind = "pass"
// stdout = "3\n5\n8\n3\n3\n"
// exit = 0
// ---
// `std::iter::Copied` as a *name*: imported, written as a return type and as a
// struct field, and stepped by `next()` and `next_back()`. `clap_builder`'s
// `MatchedArg::indices` is exactly the return-type shape (`Cloned<Iter<'_, usize>>`
// over `self.indices.iter().cloned()`) and its `Values`/`ValuesRef` hold one in a
// field, so the name has to resolve in an import and in a type path, not only in
// a chain.
//
// This build lowers a chain as a loop and a chain that is a *value* is the
// sequence it materialised, so `Copied<Iter<'a, usize>>` is that `Vec<usize>`:
// `next` takes from its front and `next_back` from its end. The arms print from
// both ends so a walk that answered the same end twice is a wrong number.
use std::iter::Copied;
use std::slice::Iter;

struct Ids {
    indices: Vec<usize>,
}

impl Ids {
    fn indices(&self) -> Copied<Iter<'_, usize>> {
        self.indices.iter().copied()
    }
}

struct Holder<'a> {
    walk: Copied<Iter<'a, usize>>,
}

fn main() {
    let ids = Ids { indices: vec![3, 4, 5] };
    let mut asked = ids.indices();
    println!("{}", asked.next().unwrap());
    println!("{}", asked.next_back().unwrap());
    let mut holder = Holder { walk: [8usize, 9].iter().copied() };
    println!("{}", holder.walk.next().unwrap());
    let doubled: Vec<usize> = ids.indices().map(|i| i * 2).collect();
    println!("{}", doubled.len());
    println!("{}", ids.indices().next().unwrap());
}
