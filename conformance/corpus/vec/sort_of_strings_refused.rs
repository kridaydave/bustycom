// kind = "refuse"
// code = "BUSTY002"
// stdout = "a\n"
// exit = 0
//
// `sort` on a `Vec<String>`: rustc's `sort` orders by `Ord for String`, which is
// byte order here and a trait implementation nothing in this build lowers. The
// vector of strings is supported — `items/vec_of_strings.rs` holds every other
// operation — and this one is refused by name rather than compiled into an order
// the strings do not have.
// ---
fn main() {
    let mut v: Vec<String> = vec!["b".to_string(), "a".to_string()];
    v.sort();
    println!("{}", v[0]);
}
