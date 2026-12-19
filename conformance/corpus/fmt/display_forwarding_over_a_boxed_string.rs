// kind = "pass"
// stdout = "alpha\n"
// exit = 0
// ---
// The passing end of the scale beside
// `display_forwarding_over_a_boxed_string_three_impls.rs`: one `Display` impl
// over a `Box<String>` compiled on master `5269f4a4`, where the same crate with
// two more impls in it refused. The count is the whole difference, so a fix that
// only answered one glue would leave this file passing and the other red.
use std::fmt;

struct A(Box<String>);

impl fmt::Display for A {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn main() {
    let a = A(Box::new(String::from("alpha")));
    println!("{}", a);
}
