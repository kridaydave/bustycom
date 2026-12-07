// kind = "pass"
// stdout = "a\nb\n"
// exit = 0
//
// Two statements in one body: the item pass runs once per body, so a body with
// more than one statement is the first thing that could be lowered only half.
// ---
fn main() { println!("a"); println!("b"); }
