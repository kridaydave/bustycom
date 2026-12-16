// kind = "pass"
// stdout = "224\n26\n2020\n10204\n10006\n"
// exit = 0
//
// `RangeBounds<usize>` read back through its own two methods, one call per range
// form. The numbers encode which `Bound` variant came back: a start that is
// `Included` adds 1, `Excluded` 100 and `Unbounded` 1000 (the total is ten times
// that), while an end that is `Included` adds 2, `Excluded` 200 and `Unbounded`
// 2000. So each line is rustc's answer as well as this build's, and an impl whose
// `end_bound` answers the wrong variant cannot print any of them:
//
//   start..end        Included(1) / Excluded(4)      2*10 + 204      -> 224
//   start..inclusive  Included(1) / Included(4)      2*10 + 6        -> 26
//   start..           Included(1) / Unbounded        2*10 + 2000     -> 2020
//   ..end             Unbounded   / Excluded(4)      1000*10 + 204   -> 10204
//   ..inclusive       Unbounded   / Included(4)      1000*10 + 6     -> 10006
//
// The sixth form, `..`, is `RangeFull` — a zero-sized type — and the call site used
// to refuse every zero-sized argument. `range_full_value_refused` pins the answer now
// that a parameter of no bytes crosses a call; its name records the refusal it was
// written for, and the case passes since the compiler outgrew it.
//
// The elements are unsuffixed (`1..4`, not `1usize..4usize`): the bound is what
// settles them at `usize`, which is the inference rustc performs and the one the
// call path had to learn.
// ---
use core::ops::{Bound, RangeBounds};

fn show<R: RangeBounds<usize>>(range: R) -> usize {
    let start = range.start_bound();
    let a = match start {
        Bound::Included(v) => *v + 1,
        Bound::Excluded(v) => *v + 100,
        Bound::Unbounded => 1000,
    };
    let end = range.end_bound();
    let b = match end {
        Bound::Included(v) => *v + 2,
        Bound::Excluded(v) => *v + 200,
        Bound::Unbounded => 2000,
    };
    a * 10 + b
}

fn main() {
    println!("{}", show(1..4));
    println!("{}", show(1..=4));
    println!("{}", show(1..));
    println!("{}", show(..4));
    println!("{}", show(..=4));
}
