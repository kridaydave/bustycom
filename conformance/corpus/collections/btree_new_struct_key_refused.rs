// kind = "pass"
// stdout = "1:a 256:b \n"
// exit = 0
//
// TLDR: a table built with no annotation over a key of this crate's own type. The
// constructor never sees the key — it opens two arguments and goes on — so both
// halves of what an annotated table is held to are read where the key arrives: the
// key's order, through the comparator its `#[derive(Ord)]` wrote, and the key's
// width. The two keys are chosen so the order is observable: `1` is `01 00 00 00`
// and `256` is `00 01 00 00`, so a table ordered by the key's bytes prints `256`
// first, and this one prints `1` first because the comparator was carried.
//
// Promoted in place: this case was written as a refusal, because a struct key was
// one this build could not order. `#1344` gave a derived `Ord` a comparator the
// table calls, so the refusal was outgrown and the case is the program it now
// compiles — the same path, the same keys, the order the stdout pins.
// ---
use std::collections::BTreeMap;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct K {
    n: u32,
}

fn main() {
    let mut m = BTreeMap::new();
    m.insert(K { n: 256 }, 'b');
    m.insert(K { n: 1 }, 'a');
    for (k, v) in m.iter() {
        print!("{}:{} ", k.n, v);
    }
    println!("");
}
