// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
//
// A `const` item declared inside a block, borrowed in a body that returns the
// reference: `impl Default for &'_ Styles` in clap_builder's styling module is
// this shape. The block const must be registered like a module const and its
// borrow promoted to read-only data, not refused as a borrow of a frame slot.
struct S {
    x: i32,
}

const fn mk() -> S {
    S { x: 7 }
}

impl Default for &'_ S {
    fn default() -> Self {
        const IN: S = mk();
        &IN
    }
}

fn main() {
    let b: &S = Default::default();
    println!("{}", b.x);
}
