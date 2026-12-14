// kind = "pass"
// stdout = "2\n3\n0\n"
// exit = 0
//
// `next()` over a vector of a text value that owns its bytes: the element moves
// out, so the answer is the whole value and the vector keeps only what is left —
// the length is 0 once both are taken. A text element used to be answered with
// the address of its slot instead, so the program was refused by name rather than
// read through an address the following call shifts the rest over.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("cde")];
    let mut it = v.into_iter();
    println!("{}", it.next().unwrap().len());
    println!("{}", it.next().unwrap().len());
    println!("{}", it.len());
}
