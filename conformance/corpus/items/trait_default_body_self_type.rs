// kind = "pass"
// stdout = "16 1\n16 1\n2 3\n1 40\n"
// exit = 0
//
// `Self` inside a *body* an impl inherited. The declaration's body is one body
// instantiated per implementing type, and every `Self` in it has to be the
// implementing type — not just the ones in its signature, which are substituted at
// each call, but the ones the body names itself: a type argument (`sz::<Self>()`),
// a direct read (`size_of::<Self>()`), and a call that returns `Self`.
//
// Both declaration orders are printed because the defect this pins was order
// dependent: the body was checked once at whichever impl was registered first, so a
// build that instantiates once answers `16 16` with `Wide` first and `1 1` with
// `Small` first. Four distinct sizes are here — 16, 1, 2/3 and 1/40 — so neither
// order can be answered from one instantiation.
// ---
use std::mem::size_of;

fn sz<T>() -> usize {
    size_of::<T>()
}

trait Sizes {
    fn bytes(&self) -> usize
    where
        Self: Sized,
    {
        sz::<Self>()
    }
    fn direct(&self) -> usize
    where
        Self: Sized,
    {
        size_of::<Self>()
    }
    fn remade(&self) -> Self
    where
        Self: Sized,
    {
        self.make()
    }
    fn make(&self) -> Self;
}

struct Wide {
    a: u64,
    b: u64,
}

struct Small {
    a: u8,
}

impl Sizes for Wide {
    fn make(&self) -> Self {
        Wide { a: self.a, b: self.b }
    }
}

impl Sizes for Small {
    fn make(&self) -> Self {
        Small { a: self.a }
    }
}

trait Other {
    fn widened(&self) -> usize
    where
        Self: Sized,
    {
        sz::<Self>()
    }
}

struct Big {
    v: [u64; 5],
}

impl Other for Small {}

impl Other for Big {}

fn main() {
    let w = Wide { a: 1, b: 2 };
    let s = Small { a: 3 };
    let g = Big { v: [0; 5] };
    println!("{} {}", w.bytes(), s.bytes());
    println!("{} {}", w.direct(), s.direct());
    println!("{} {}", w.remade().b, s.remade().a);
    println!("{} {}", s.widened(), g.widened());
}
