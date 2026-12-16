// kind = "error"
// code = "E0277"
//
// ---
// The refusal direction of `expr/iter_reference_element_item.rs`: with the item of
// `words.iter()` at rustc's `&&str`, `enumerate`'s pair is `(usize, &&str)` and a
// collection of `(usize, &str)` does not hold — rustc says "a value of type
// `Vec<(usize, &str)>` cannot be built from an iterator over elements of type
// `(usize, &&str)`", and so does this build.
//
// It is the row that keeps the widening honest. A build that answered the pair
// `(usize, &str)` compiled this program — the collection's own type would have
// matched — while refusing the program the same chain is *for*: a wrong answer in
// the accept direction, which no passing case can see.
fn main() {
    let words: Vec<&str> = vec!["a", "b"];
    let bad: Vec<(usize, &str)> = words.iter().enumerate().collect();
    println!("{:?}", bad);
}
