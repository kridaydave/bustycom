// kind = "error"
// code = "E0308"
//
// Two elements of one array disagree, in an array a type parameter is the element
// of. Before the element slot was substituted the mismatch was reported at the
// parameter — "expected `{type parameter}`, found `i64`", pointing at the first
// element — because `[T; 2]` reached the call still open and `T` settled on the
// first literal it met. The element substitutes now, so the second element is the
// one that disagrees and the diagnostic is rustc's own: `expected `i64`, found
// `bool``, at the same column rustc names.
// ---
fn take_arr<T: Copy>(xs: [T; 2]) -> T { xs[0] }
fn main() { println!("{}", take_arr([3i64, true])); }
