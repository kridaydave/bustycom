// A generic unit struct's value takes its arguments from the place it is used,
// under either spelling. `core::marker::PhantomData` written out in full is the
// same value as the one a `use` shortens, so a struct field declared
// `PhantomData<u8>` names the argument for both. Before this, only the shortened
// spelling compiled and the qualified one reported a generic argument that nothing
// determined.
struct Full {
    h: core::marker::PhantomData<u8>,
    n: usize,
}

struct Short {
    h: std::marker::PhantomData<u16>,
    n: usize,
}

struct Nested {
    pair: (std::marker::PhantomData<u32>, usize),
}

fn main() {
    let f = Full { h: core::marker::PhantomData, n: 3 };
    println!("{} {}", f.n, core::mem::size_of_val(&f.h));
    let s = Short { h: std::marker::PhantomData, n: 5 };
    println!("{} {}", s.n, core::mem::size_of_val(&s.h));
    let n = Nested { pair: (std::marker::PhantomData, 7) };
    println!("{} {}", n.pair.1, core::mem::size_of_val(&n.pair));
}
