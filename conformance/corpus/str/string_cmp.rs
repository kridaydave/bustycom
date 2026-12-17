// kind = "pass"
// stdout = "Less Greater Equal\nLess\ntrue\n"
// exit = 0
// ---
// `String::cmp` is the byte order `<` already answers, and it is total: two
// identifiers compared as their text is `proc-macro2`'s `Ident::cmp`.
fn main() {
    let a = String::from("ab");
    let b = String::from("ac");
    let c = String::from("ab");
    println!("{:?} {:?} {:?}", a.cmp(&b), b.cmp(&a), a.cmp(&c));
    println!("{:?}", String::from("").cmp(&a));
    println!("{}", a < b);
}
