//! Sixteen instantiations of the same pipeline: what monomorphisation pays for
//! code size, which is the instruction-footprint half of the argument.
use generics_cost::collect::{self, Kind};
use generics_cost::Rec;
use std::cmp::Ordering;

macro_rules! kinds {
    ($($name:ident => $c:expr),* $(,)?) => {
        $(
            struct $name;
            impl Kind for $name {
                #[inline(always)]
                fn mix(&self, acc: u64, x: u64) -> u64 {
                    acc.wrapping_mul($c).wrapping_add(x)
                }
                #[inline(always)]
                fn weigh(&self, r: Rec) -> u64 {
                    r.a.wrapping_mul($c) ^ r.b
                }
                #[inline(always)]
                fn order(&self, x: Rec, y: Rec) -> Ordering {
                    self.weigh(x).cmp(&self.weigh(y))
                }
            }
        )*
    };
}

kinds! {
    K0 => 3, K1 => 5, K2 => 7, K3 => 11,
    K4 => 13, K5 => 17, K6 => 19, K7 => 23,
    K8 => 29, K9 => 31, K10 => 37, K11 => 41,
    K12 => 43, K13 => 47, K14 => 53, K15 => 65537,
}

fn main() {
    let n: usize = 12_500;
    let mut acc = 0u64;
    acc ^= collect::full_mono(&K0, n);
    acc ^= collect::full_mono(&K1, n);
    acc ^= collect::full_mono(&K2, n);
    acc ^= collect::full_mono(&K3, n);
    acc ^= collect::full_mono(&K4, n);
    acc ^= collect::full_mono(&K5, n);
    acc ^= collect::full_mono(&K6, n);
    acc ^= collect::full_mono(&K7, n);
    acc ^= collect::full_mono(&K8, n);
    acc ^= collect::full_mono(&K9, n);
    acc ^= collect::full_mono(&K10, n);
    acc ^= collect::full_mono(&K11, n);
    acc ^= collect::full_mono(&K12, n);
    acc ^= collect::full_mono(&K13, n);
    acc ^= collect::full_mono(&K14, n);
    acc ^= collect::full_mono(&K15, n);
    println!("{}", std::hint::black_box(acc));
}
