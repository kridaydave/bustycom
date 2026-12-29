// kind = "pass"
// stdout = "[\"a\", \"b\"]\n"
// exit = 0
//
// `{:?}` of an element that is itself a vector. The element is an address into
// the outer vector; formatting it now reads the inner three words through the
// shared, read-only view so the outer vector still owns the block.
// ---
fn main() {
    let mut text: Vec<Vec<String>> = Vec::new();
    text.push(vec!["a".to_string(), "b".to_string()]);
    println!("{:?}", text[0]);
}
