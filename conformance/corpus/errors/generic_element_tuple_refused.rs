// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
//
// The element is a tuple with the parameter in its first slot, and the call names no
// argument: `T` comes from the argument's `(u8, u8)`.
//
// This row was written as a refusal by #545, where the element had no rule of its own:
// `unify_elem` enumerated the element variants it knew and ended in `_ => None`, so a
// tuple element holding an open argument never unified and the wall was named instead.
// The tail now asks the types themselves, and the tuple rule that already unifies its
// members settles this one.
fn take<T>(v: Vec<(T, u8)>) -> usize {
    v.len()
}

fn main() {
    let v = vec![(1u8, 2u8)];
    println!("{}", take(v));
}
