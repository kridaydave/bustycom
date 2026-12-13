// kind = "refuse"
// code = "BUSTY002"
// stdout = "[\"a\", \"b\"]\n"
// exit = 0
//
// `{:?}` of an element that is itself a vector. The element is an address into
// the outer vector, and printing it would have to read the inner three words
// through that address; a copy of the header is what this build can make, and a
// copy frees the inner block that the outer vector still owns — a double free that
// valgrind reports as an invalid free at exit. Refused by name until the print
// reads through the address the way `v[0].len()` already does.
//
// The `stdout` and `exit` lines are what rustc does with this program.
// ---
fn main() {
    let mut text: Vec<Vec<String>> = Vec::new();
    text.push(vec!["a".to_string(), "b".to_string()]);
    println!("{:?}", text[0]);
}
