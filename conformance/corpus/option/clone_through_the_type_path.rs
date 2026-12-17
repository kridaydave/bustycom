// kind = "pass"
// stdout = "Some(7) Some(7)\n"
// exit = 0
//
// `Option::clone(&o)`: the same spelling over the second container — the type's
// own name, then the item the type resolves it to, then the reference as the
// receiver. `Option` has no def here, so the path form is answered from the
// container the name stands for.
// ---
fn main() {
    let o: Option<i64> = Some(7);
    let p = Option::clone(&o);
    println!("{:?} {:?}", o, p);
}
