// kind = "pass"
// stdout = "2 2\n"
// exit = 0
//
// `[T; 2]` as a parameter, twice at two widths: the length is written and the
// element is what the argument settles, so the call is what says whether the
// callee's body holds `[i64; 2]` or `[u64; 2]` — and a body still holding the
// parameter is refused at codegen rather than answered at the wrong width.
// ---
fn arr_len<T>(xs: [T; 2]) -> usize {
    xs.len()
}

fn main() {
    println!("{} {}", arr_len([3i64, 4]), arr_len([5u64, 6]));
}
