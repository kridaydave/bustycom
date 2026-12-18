// kind = "pass"
// stdout = "bound\n"
// exit = 0
//
// The same bound, satisfied: an `impl` that implements both crosses, and a value
// of the dependent's own type reaches the trait the dependency declared. Carrying
// the bound must not make an `impl` that does satisfy it fail.
// ---
use helper::{Base, Tagged};

struct Local;

impl Base for Local {}
impl Tagged for Local {}

fn tag<T: Tagged>(_: T) -> &'static str {
    "bound"
}

fn main() {
    println!("{}", tag(Local));
}
