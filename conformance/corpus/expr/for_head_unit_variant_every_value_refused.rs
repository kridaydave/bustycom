// kind = "error"
// code = "E0005"
//
// The same head as `for_head_aliased_unit_variant_refused`, over a sequence
// whose values *are* the variant the name stands for. rustc still refuses it:
// the pattern is refutable against the type, and no value it is handed makes the
// other variant exist or not.
//
// Settled under rustc 1.100.1 before it was pinned — `pattern `E::B(_)` not
// covered`, the same sentence as the mixed sequence.
// ---
enum E {
    A,
    B(u8),
}
use E::A as N;

fn main() {
    let v = [E::A, E::A];
    for N in v {}
    println!("{}", v.len());
}
