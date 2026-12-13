// kind = "pass"
// stdout = "heap\n\"heap\"\n"
// exit = 0
//
// `{}` and `{:?}` of a `&String`: the borrow formats as the view it derefs to.
// Reading the pointee as the owned string instead formatted a value the reference
// does not own and released it, so the program printed its line and then aborted
// with `free(): double free detected`.
// ---
fn main() {
    let s = String::from("heap");
    let r: &String = &s;
    println!("{r}");
    println!("{:?}", r);
}
