// kind = "pass"
// stdout = "6 xy\n"
// exit = 0
//
// `into_iter()` by value over a temporary whose element owns a buffer. The loop
// takes the vector's buffer rather than copying elements out of it, so each
// `String` moves exactly once: the total is the three lengths, and the two parts
// are appended without either of them being released twice. Reading the elements
// out of a borrowed sequence is the shape that aborted with a double free, which
// is why this one was refused by name instead of lowered.
// ---
fn main() {
    let total: usize = vec![String::from("a"), String::from("bb"), String::from("ccc")].into_iter().map(|s| s.len()).sum();
    let mut joined = String::new();
    for part in vec![String::from("x"), String::from("y")].into_iter() {
        joined.push_str(&part);
    }
    println!("{} {}", total, joined);
}
