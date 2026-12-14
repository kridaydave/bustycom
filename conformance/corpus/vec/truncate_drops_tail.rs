// kind = "pass"
// stdout = "len 4 cap 4\ndrop 3\ndrop 4\nafter 2\npast 2\ndrop 1\ndrop 2\nempty 0\nagain 1\ndrop 5\n"
// exit = 0
//
// `truncate(n)` releases exactly the elements from `n` on, in order, and keeps the
// buffer: `drop 3`/`drop 4` are the two it gave up, and the capacity line before
// them is what says the storage stayed. An `n` past the length is a no-op, and a
// `truncate(0)` is `clear` — every element, once each, then a reusable buffer.
// ---
struct D(u32);
impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let mut v: Vec<D> = Vec::new();
    v.push(D(1));
    v.push(D(2));
    v.push(D(3));
    v.push(D(4));
    println!("len {} cap {}", v.len(), v.capacity());
    v.truncate(2);
    println!("after {}", v.len());
    v.truncate(9);
    println!("past {}", v.len());
    v.truncate(0);
    println!("empty {}", v.len());
    v.push(D(5));
    println!("again {}", v.len());
}
