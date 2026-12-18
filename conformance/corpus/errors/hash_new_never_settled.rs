// kind = "error"
// code = "E0282"
//
// The same, on a `HashMap`: a constructor that settles its arguments from any use
// would compile this program and print `0`, and rustc's answer is E0282 at the
// line that built the table.
//
// One table is one diagnostic however many arguments it opened, which is what the
// refusal's count pins here as well as its code.
// ---
use std::collections::HashMap;

fn main() {
    let counts = HashMap::new();
    println!("{}", counts.len());
}
