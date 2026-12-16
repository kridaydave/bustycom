// `impl Copy for str`: the bare `str` is unsized and never a value, which rustc
// reports as E0206 beside E0117 and this build reports as E0206 alone.
// `Ty::StrPointee` already answers `is_copy` with no, so the `Copy` impl itself was
// the whole of the hole — nothing walked a non-struct's fields, and the impl was
// accepted with no row behind it. `conformance/corpus/errors/impl_copy_for_unsized_str.rs`
// records both of rustc's codes.
impl Copy for str {}

fn main() {}
