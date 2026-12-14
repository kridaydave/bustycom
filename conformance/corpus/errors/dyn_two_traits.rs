// kind = "error"
// code = "E0225"
//
// `dyn Read + Write`: a second *trait* beside the object's own. rustc refuses it
// with E0225 — a trait object carries one trait's methods, and a second non-auto
// trait asks for a second table — and accepts `+ Send`, `+ Sync` and lifetimes in
// that position, which is what an error payload writes. This build's table is one
// trait's flattened methods, so the same list is refused in the same words, and the
// code is rustc's rather than a refusal class.
// ---
trait Read {
    fn read(&self) -> i64;
}

trait Write {
    fn write(&self) -> i64;
}

struct Node {
    value: i64,
}

impl Read for Node {
    fn read(&self) -> i64 {
        self.value
    }
}

impl Write for Node {
    fn write(&self) -> i64 {
        self.value * 2
    }
}

fn total(n: &(dyn Read + Write)) -> i64 {
    n.read() + n.write()
}

fn main() {
    let node = Node { value: 4 };
    println!("{}", total(&node));
}
