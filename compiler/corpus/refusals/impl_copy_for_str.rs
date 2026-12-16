// `impl Copy for str`: the bare `str` is unsized and never a value, which rustc
// reports as E0206 beside E0117. `Ty::StrPointee` already answers `is_copy` with
// no, so the `Copy` impl itself was the whole of the hole — nothing walked a
// non-struct's fields, and the impl was accepted with no row behind it.
impl Copy for str {}

fn main() {}
