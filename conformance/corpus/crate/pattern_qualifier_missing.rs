// kind = "error"
// code = "E0433"
//
// A pattern whose qualifier names nothing, matched against a value that is not an
// enum: rustc reads the path first and refuses to resolve it (`E0433`) before it
// reports the type mismatch.
// ---
fn main() {
    println!("{}", match 1 {
        ::nope::V => 1,
        _ => 2,
    });
}
