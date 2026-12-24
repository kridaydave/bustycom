// `Bound::<&T>::cloned` where `T` is neither `Copy` nor `Clone`: the bound is
// `Clone`, so the method exists and its obligation does not hold — rustc's own
// answer, which this build must not soften into a copy.
use std::ops::Bound;

struct NoClone(i64);

fn main() {
    let x = NoClone(3);
    let bound = Bound::Included(&x);
    let _owned = bound.cloned();
}
