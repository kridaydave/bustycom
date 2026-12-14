// kind = "error"
// code = "E0308"
//
// The open-parameter half of the same rule: `fn fill<T>(x: &mut T)` called with
// `&v` must still refuse after the shared reborrow is accepted in the other
// direction. An open `&mut T` is the one shape where a symmetric widening would
// have been a soundness hole — it would let a shared place be written through —
// so this case is the guard on that arm of `unify`.
// ---
fn fill<T>(x: &mut T) -> u32
where
    T: Copy,
{
    let _ = x;
    0
}

fn main() {
    let v = 3u32;
    println!("{}", fill(&v));
}
