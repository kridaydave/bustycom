// kind = "error"
// code = "E0382"
//
// `or_else` takes the option by value, so the binding has given its payload away
// and a second use of it is rustc's `E0382`. Without the move record this
// compiled and read a buffer the answer already owned.
// ---
fn main() {
    let s: Option<String> = Some(String::from("a"));
    let r = s.or_else(|| None);
    println!("{}", r.unwrap());
    println!("{}", s.is_some());
}
