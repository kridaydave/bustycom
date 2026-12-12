// kind = "error"
// code = "E0603"
// ---
//
// Binding an alias import in the type namespace does not reach privacy: a type
// alias that is not `pub` is still refused from outside its module.
mod m {
    type P = u8;
}
use m::P;
fn main() {}
