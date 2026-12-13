// kind = "pass"
// stdout = "1 8 40\n3\n"
// exit = 0
//
// The two shapes that must survive the `Self: ?Sized` rule for a declaration's body.
//
// First, the clause lifts the rule: `sized` writes `where Self: Sized`, so the body
// may name `Self` where a size is required, and it computes three different answers —
// 1 for `Small`, 8 for `Wide`, 40 for `Big` — so a build that resolves `Self` once,
// at whichever impl it saw first, cannot answer the line.
//
// Second, and the reason this row exists beside the refusal: `&Self` with no clause
// at all. A reference to an unsized type is legal, so a rule that refused every bare
// `Self` in a declaration's body would fail here — the row is what distinguishes the
// size rule from a blanket one. `peek`'s three impls each return `&Self`, which is
// the value the `&Self` in the declaration's own return type is read through.
// ---
use std::mem::size_of;

fn sz<T>() -> usize {
    size_of::<T>()
}

trait Sizes {
    fn sized(&self) -> usize
    where
        Self: Sized,
    {
        sz::<Self>()
    }
    fn peek(&self) -> &Self;
}

struct Small {
    a: u8,
}

struct Wide {
    a: u64,
}

struct Big {
    v: [u64; 5],
}

impl Sizes for Small {
    fn peek(&self) -> &Self {
        self
    }
}

impl Sizes for Wide {
    fn peek(&self) -> &Self {
        self
    }
}

impl Sizes for Big {
    fn peek(&self) -> &Self {
        self
    }
}

fn main() {
    let s = Small { a: 3 };
    let w = Wide { a: 8 };
    let g = Big { v: [0; 5] };
    println!("{} {} {}", s.sized(), w.sized(), g.sized());
    println!("{}", s.peek().a);
}
