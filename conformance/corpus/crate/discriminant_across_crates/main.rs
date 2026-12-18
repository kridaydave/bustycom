// kind = "pass"
// stdout = "301 200\n"
// exit = 0
//
// A variant's discriminant crosses with it. Counting from the dependent's own
// enumeration order is right only until one variant is written explicitly: this
// enum's second variant is 301, and a dependent that numbered `0, 1` printed 1.
// ---
fn main() {
    println!("{} {}", helper::Code::Moved as i64, helper::Code::Ok as i64);
}
