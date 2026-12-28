// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A default method of a generic trait coerces its own parameter to a trait
// object backed by a blanket impl (impl<T: Visitor> Expected for T). The open
// check accepts the coercion against the parameter's bound, and the dependent
// builds the table for its own implementing type.
// ---
use helper::Visitor;

struct V;

impl helper::Visitor for V {
    fn expecting(&self) -> u8 {
        9
    }
}

struct Bad;

impl helper::Error for Bad {
    fn invalid(_v: &str, exp: &dyn helper::Expected) -> Self {
        println!("{}", exp.show());
        Bad
    }
}

fn main() {
    let _: Result<u8, Bad> = V.visit_str("x");
}
