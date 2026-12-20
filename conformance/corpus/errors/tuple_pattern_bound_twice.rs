// kind = "error"
// code = "E0416"
// ---
//
// The other direction, kept: one name twice in a tuple pattern is rustc's
// `E0416`. A bare `None` is *not* this shape — it names a variant — so the
// refusal here is about `x` alone, which binds twice.
fn main() {
    let (a, b): (Option<u8>, Option<u8>) = (None, None);
    match (a, b) {
        (x, x) => println!("{}", x as u8),
        _ => println!("no"),
    }
}
