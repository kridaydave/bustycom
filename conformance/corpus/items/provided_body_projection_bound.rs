// kind = "pass"
// stdout = "true\nfalse\n"
// exit = 0
//
// A provided method's body dispatches a *bound's* method on the projection
// `Self::Mask`: `self.movemask().has_non_zero()`, where `CmpEq::Mask: MoveMask`.
// memchr's `vector.rs:78` is this body, and it is reached at a concrete
// instantiation — the generic `find` settles `X = u32`, so `Self` is `u32` and
// `Self::Mask` is `Sensible` — which is a body written in the trait's module but
// checked from a call site in another.
//
// Two rules have to hold together. The body resolves its names in the module the
// trait was declared in (`places` gives a provided body the trait's module, so
// `MoveMask` is in scope inside `vector` even though `mod sse` imports only what
// its own impls write), and the body's own `module_of` is read through a vector
// that is sorted before the impls are registered.
// ---
trait MoveMask: Copy {
    fn has_non_zero(self) -> bool;
}

trait CmpEq: Copy {
    type Mask: MoveMask;
    fn movemask(self) -> Self::Mask;
    fn will_be(self) -> bool {
        self.movemask().has_non_zero()
    }
}

trait Vector: Copy {
    type Eq: CmpEq;
    fn cmpeq(self, other: Self) -> Self::Eq;
}

#[derive(Copy, Clone)]
struct Sensible(u32);

impl MoveMask for Sensible {
    fn has_non_zero(self) -> bool {
        self.0 != 0
    }
}

mod sse {
    use super::{CmpEq, Sensible, Vector};

    impl Vector for u32 {
        type Eq = u32;
        fn cmpeq(self, other: u32) -> u32 {
            if self == other {
                1
            } else {
                0
            }
        }
    }

    impl CmpEq for u32 {
        type Mask = Sensible;
        fn movemask(self) -> Sensible {
            Sensible(self)
        }
    }
}

fn find<X: Vector>(v: X, w: X) -> bool {
    let eq = v.cmpeq(w);
    eq.will_be()
}

fn main() {
    println!("{}", find::<u32>(5, 5));
    println!("{}", find::<u32>(5, 7));
}
