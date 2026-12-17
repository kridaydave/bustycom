// kind = "pass"
// stdout = "true 5\nfalse 0\n"
// exit = 0
//
// A *provided* method's body dispatches a method a bound on an associated-type
// projection provides: `CmpEq::will_have_non_zero` calls
// `self.movemask().has_non_zero()`, where `movemask` answers `Self::Mask` and
// `Self::Mask: MoveMask` is the only place `MoveMask` is reached from. memchr
// 2.8.4's `src/vector.rs:78` is this shape and it is the wall that crate stops at.
//
// This build resolved the provided body's names from the *crate root* rather than
// from the module that wrote the body: registration recorded no `places` row for a
// trait declaration's default-bodied method defs (an `impl`'s method rows get one),
// so `module_of` answered `CRATE_ROOT` and the lookups that ask "is this trait in
// scope" asked about the root. The refusal came out as E0599 saying the trait
// `MoveMask` provides it and is not in scope here — a sentence false twice over,
// since the trait is in scope and the receiver is a projection the source wrote as
// `Self::Mask`, which the message named as `struct SensibleMoveMask`.
//
// Both answers are printed so a build that ran the wrong one cannot pass: a mask
// with four bits set prints `true 5` (`bits_set` 4, plus one for the caller's own
// `mask.has_non_zero()` on the projection), and an all-zero mask takes the other
// branch and prints `false 0`.
// ---
mod vector {
    pub(crate) trait MoveMask: Copy {
        fn has_non_zero(self) -> bool;
        fn bits_set(self) -> u32;
    }

    #[derive(Clone, Copy)]
    pub(crate) struct SensibleMoveMask(u32);

    impl MoveMask for SensibleMoveMask {
        fn has_non_zero(self) -> bool {
            self.0 != 0
        }
        fn bits_set(self) -> u32 {
            self.0.count_ones()
        }
    }

    pub(crate) trait CmpEq: Copy {
        type Mask: MoveMask;
        fn movemask(self) -> Self::Mask;
        fn or(self, other: Self) -> Self;
        fn will_have_non_zero(self) -> bool {
            self.movemask().has_non_zero()
        }
        fn masked_bits(self) -> u32 {
            self.movemask().bits_set()
        }
    }

    pub(crate) trait Vector: Copy {
        type Eq: CmpEq;
        fn cmpeq(self, other: Self) -> Self::Eq;
    }

    #[derive(Clone, Copy)]
    pub(crate) struct Chunk {
        bits: u32,
    }

    impl Chunk {
        pub(crate) fn new(bits: u32) -> Chunk {
            Chunk { bits }
        }
    }

    impl Vector for Chunk {
        type Eq = Chunk;
        fn cmpeq(self, other: Self) -> Chunk {
            Chunk { bits: self.bits ^ other.bits }
        }
    }

    impl CmpEq for Chunk {
        type Mask = SensibleMoveMask;
        fn movemask(self) -> SensibleMoveMask {
            SensibleMoveMask(self.bits & 0xFFFF)
        }
        fn or(self, other: Self) -> Self {
            Chunk { bits: self.bits | other.bits }
        }
    }
}

mod searcher {
    use crate::vector::{CmpEq, MoveMask, Vector};

    pub(crate) fn scan<V: Vector>(needles: V, hay: V) -> (bool, u32) {
        let eq = needles.cmpeq(hay);
        let joined = eq.or(eq);
        if joined.will_have_non_zero() {
            let mask = eq.movemask();
            let extra = if mask.has_non_zero() { 1 } else { 0 };
            (true, joined.masked_bits() + extra)
        } else {
            (false, 0)
        }
    }
}

fn main() {
    let (hit, bits) = searcher::scan::<vector::Chunk>(vector::Chunk::new(0b1010_0101), vector::Chunk::new(0));
    let (miss, none) = searcher::scan::<vector::Chunk>(vector::Chunk::new(0b1), vector::Chunk::new(0b1));
    println!("{hit} {bits}");
    println!("{miss} {none}");
}
