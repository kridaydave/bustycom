// kind = "error"
// code = "E0618"
//
// A unit struct called with parentheses: the name is a value, but not a function —
// rustc's `E0618`, not the `E0423` a type with no value of that name gets.
// ---
struct P;

fn main() {
    println!("{}", P());
}
