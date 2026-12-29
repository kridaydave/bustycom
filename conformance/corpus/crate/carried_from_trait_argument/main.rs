// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A dependency's generic `From<I> for Bag` impl is carried across the crate
// boundary, with `I` determined by the trait argument rather than by the impl's
// self type. `Bag::new` calls `Self::from(iter)` inside its own carried generic
// body; the instantiation must use the recorded type arguments instead of the
// unbound impl parameters (which used to become `()` and be indexed/sliced in
// codegen).
// ---
fn total<I>(iter: I) -> u64
where
    I: IntoIterator<Item = u64>,
{
    let b = helper::Bag::new(iter);
    b.0
}

fn main() {
    let v = [1u64, 2, 3];
    println!("{}", total(v));
}
