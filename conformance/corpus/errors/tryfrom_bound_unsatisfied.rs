// kind = "error"
// code = "E0277"
//
// A `TryFrom<i64>` bound is asked at the instantiation, not materialised into a
// yes: an `&str` has no `TryFrom<i64>` in rustc, and the call is its `E0277`.
//
// This is the guard on the other side of `crate/tryfrom_bound_on_parameter.rs`.
// That case needed a bound on a prelude trait to produce a trait row at all, so
// the row now exists before any `impl` does — and a row that exists is one an
// obligation can be *asked* against. Answering every `TryFrom` question by fiat
// would compile this program; rustc's `u8: TryFrom<i64>` holds and this
// `&str: TryFrom<i64>` does not, so the answer is the integer matrix and the
// blanket over `From`, not the name.
// ---
fn take<T: TryFrom<i64>>(_value: T) {}

fn main() {
    take("text");
}
