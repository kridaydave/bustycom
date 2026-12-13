// kind = "pass"
// stdout = "1 7\n41\n2 9 8\n"
// exit = 0
// ---
// A builtin written as a path. `alloc::boxed::Box` and `std::boxed::Box` are the
// same `Box` a `use` of the module binds, and rustc resolves both spellings; only
// the import was accepted here before, so a field written the way `memchr`'s
// `cow.rs` writes one — `alloc::boxed::Box<[u8]>` — was `E0425 cannot find type
// `Box``. The field, a spelled return type and the `Vec` sibling are the shapes
// that were refused.
extern crate alloc;

struct Cache {
    seed: alloc::boxed::Box<u8>,
    width: u8,
}

fn next() -> std::boxed::Box<u8> {
    Box::new(41u8)
}

fn rows() -> alloc::vec::Vec<u8> {
    let mut v: Vec<u8> = Vec::new();
    v.push(9);
    v.push(8);
    v
}

fn main() {
    let c = Cache { seed: Box::new(1u8), width: 7 };
    println!("{} {}", *c.seed, c.width);
    let n = next();
    println!("{}", *n);
    let r = rows();
    println!("{} {} {}", r.len(), r[0], r[1]);
}
