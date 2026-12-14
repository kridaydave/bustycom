// kind = "pass"
// stdout = "1\n2\n1\n"
// exit = 0
//
// A reference to a zero-sized type. A zero-sized place has an address and no bytes,
// and a reference is one word whatever its pointee's size, so `&Z` is the same
// reference any other place takes and the slot's address is the pointer. The build
// refused it by name (`a reference to the zero-sized type`), which said it had no
// way to spell `&Z`: it did, and the refusal was the only thing in the way.
//
// The three lines are the three positions that were refused together:
//
// 1. a zero-sized local, with a method called through the reference;
// 2. the same local coerced to a trait object (`&Z as &dyn T`), which shares the
//    arm with the reference itself — the trait-object refusal is a *neighbour* in
//    that function, not this condition, and `&dyn T` over a sized type keeps
//    working;
// 3. a temporary-extension shape, `&make()`, which rustc extends to the binding.
//
// Still refused by their own units, with cases elsewhere: `Box<Z>`, `Vec<Z>` and an
// array whose element is zero-sized.
// ---
struct Z;

impl Z {
    fn touch(&self) -> u8 {
        1
    }
}

trait T {
    fn t(&self) -> u8;
}

impl T for Z {
    fn t(&self) -> u8 {
        2
    }
}

fn make() -> Z {
    Z
}

fn main() {
    let z = Z;
    let p: &Z = &z;
    println!("{}", p.touch());
    let d: &dyn T = &z;
    println!("{}", d.t());
    let q: &Z = &make();
    println!("{}", q.touch());
}
