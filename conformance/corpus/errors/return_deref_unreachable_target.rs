// kind = "error"
// code = "E0308"
//
// ---
// The refusal the return position's deref chain must keep. `&Box<Kind>` reaches
// `Kind` and no further, and the return type here is a `&Other` — a type `Deref`
// never names — so rustc answers `E0308` and the same program built by a chain
// that answered the box's own reference to nothing would store a `&Kind` where a
// `&Other` was promised.
//
// The `Vec` case is the second half: `&Box<Vec<u8>>` reaches `&Vec<u8>` and
// `&[u8]`, and a `&String` is neither, so the chain does not make the third type
// reachable by passing through the first two.
struct Kind {
    n: u32,
}

struct Other {
    m: u32,
}

struct Wrap(Box<Kind>);

impl Wrap {
    fn other(&self) -> &Other {
        &self.0
    }
}

struct Bag(Box<Vec<u8>>);

impl Bag {
    fn text(&self) -> &String {
        &self.0
    }
}

fn main() {
    let w = Wrap(Box::new(Kind { n: 1 }));
    let b = Bag(Box::new(vec![1u8]));
    println!("{} {}", w.other().m, b.text().len());
}
