// An `impl` proves its trait's *marker* supertraits: `trait Num: Copy` means an
// `impl Num for S` owes `S: Copy`, and rustc refuses one for a type that is not
// `Copy` with E0277. The obligation is asked of the declaring trait, so it holds
// whether or not some other item in the crate named `Copy` first — the half of
// this shape a parameter's bound does not reach.
//
// Both directions of the accept side here: a struct whose `Copy` comes from a
// derive, a struct that writes `impl Copy` by hand, a tuple and a scalar (the
// shapes rustc's builtin impls cover with no row of their own), and the two-deep
// chain `Small: Num: Copy`, whose impl owes the marker through `Num`.
trait Num: Copy {
    fn id(self) -> u64;
}

#[derive(Clone, Copy)]
struct Pair(u64, u64);

struct Manual(u8);

impl Clone for Manual {
    fn clone(&self) -> Manual {
        Manual(self.0)
    }
}

impl Copy for Manual {}

impl Num for u8 {
    fn id(self) -> u64 {
        self as u64
    }
}

impl Num for (u8, i64) {
    fn id(self) -> u64 {
        self.0 as u64 + self.1 as u64
    }
}

impl Num for Pair {
    fn id(self) -> u64 {
        self.0 + self.1
    }
}

impl Num for Manual {
    fn id(self) -> u64 {
        self.0 as u64
    }
}

trait Small: Num {}

#[derive(Clone, Copy)]
struct Tiny(u8);

impl Num for Tiny {
    fn id(self) -> u64 {
        self.0 as u64 * 2
    }
}

impl Small for Tiny {}

fn main() {
    let t = Tiny(4);
    println!("{} {} {} {}", 7u8.id(), (2u8, 3i64).id(), Pair(5, 6).id(), Manual(8).id());
    println!("{}", t.id());
}
