// kind = "pass"
// stdout = "hello\n"
// exit = 0
//
// The first slice's program, the one commit that runs end to end. It is the
// floor of the corpus: if this case does not pass, nothing does.
// ---
fn main() { println!("hello"); }
