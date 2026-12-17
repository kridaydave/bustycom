// kind = "pass"
// stdout = "0\n0\n0 0\n"
// exit = 0
// ---
// An argument position names the element too: a `&[T]` parameter takes `&[]`, a
// `[T; 0]` parameter takes `[]`, and a turbofish's substitution settles both —
// `identity::<[i32; 0]>([])` and `identity::<&[u8]>(&[])`. The slice form is the one
// that reads the expectation through a borrow, so it is the half a change to the
// literal's own check alone would miss.
fn len_of_slice(xs: &[i32]) -> usize {
    xs.len()
}

fn len_of_array(xs: [i32; 0]) -> usize {
    xs.len()
}

fn identity<T>(x: T) -> T {
    x
}

fn main() {
    println!("{}", len_of_slice(&[]));
    println!("{}", len_of_array([]));
    let a = identity::<[i32; 0]>([]);
    let s = identity::<&[u8]>(&[]);
    println!("{} {}", a.len(), s.len());
}
