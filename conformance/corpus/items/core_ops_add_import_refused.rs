// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// An import of `core::ops::Add`. The module is present and its items are not: a probe
// of fifteen of them found `Deref` and `Drop` resolving and every other —
// `Add`, `AddAssign`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`, `Not`, `BitAnd`, `BitOr`,
// `Shl`, `Index`, `Range`, `RangeInclusive`, `FnOnce` — refused by name. So this is a
// surface gap, not a resolution one, and it is the second wall the distance-tree
// fixture's `zmij` 1.0.23 meets: `core::arch` is landed, and what still refuses in that
// crate is the ten `core::ops` imports in its `src/traits.rs`.
// ---
use core::ops::Add;

fn main() {
    println!("{}", 1);
}
