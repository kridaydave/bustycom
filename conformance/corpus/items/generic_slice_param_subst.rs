// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `&[T]`: the element is the parameter, and the reference itself is the two-word
// view. The refusal this case pins named the whole reference —
// `expected &[{type parameter}], found &[i64]` — because the element never
// substituted, which is the same missing walk one shape over.
// ---
fn slice_len<T>(xs: &[T]) -> usize {
    xs.len()
}

fn main() {
    let a = [1i64, 2, 3];
    println!("{}", slice_len(&a));
}
