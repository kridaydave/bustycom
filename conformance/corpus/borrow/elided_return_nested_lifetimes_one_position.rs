// kind = "pass"
// stdout = "x\n3 5\n"
// exit = 0
//
// The three shapes a *count of occurrences* refuses and rustc builds: one parameter
// whose type writes one lifetime more than once. rustc counts **distinct** lifetimes
// per parameter and sums them, so a repeated `'a` inside one parameter is one
// position and the elided return has somewhere to come from.
//
// * `first<'a>(xs: &'a [&'a str]) -> &str` — a slice of borrowed text, `x` here;
// * `tuple<'a>(x: &'a (u32, &'a u32)) -> &u32` — the lifetime behind a tuple;
// * `vector<'a>(x: &'a Vec<&'a u32>) -> &u32` — the same behind a type argument.
//
// The refused neighbour is one parameter with **two** distinct lifetimes
// (`elided_return_two_lifetimes_in_one_parameter.rs`), which is what keeps the dedupe
// from becoming "count nothing".
// ---
fn first<'a>(xs: &'a [&'a str]) -> &str {
    xs[0]
}

fn tuple<'a>(x: &'a (u32, &'a u32)) -> &u32 {
    &x.0
}

fn vector<'a>(x: &'a Vec<&'a u32>) -> &u32 {
    x[0]
}

fn main() {
    let a = "x";
    let b = "y";
    println!("{}", first(&[a, b]));
    let n = 5u32;
    println!("{} {}", tuple(&(3, &n)), vector(&vec![&n]));
}
