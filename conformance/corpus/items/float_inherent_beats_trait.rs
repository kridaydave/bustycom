// kind = "pass"
// stdout = "1.5 2.5\n"
// exit = 0
//
// The other half of `float_trait_method_in_scope`: a name the float's builtin
// table does hold is answered by it even with a trait impl of that name in scope,
// which is rustc's precedence — `f64::abs` is an inherent method of the type, and
// an inherent method wins over a trait's. A build that asked the impls first would
// print `7 7` here.
// ---
trait OwnAbs {
    fn abs(self) -> u32;
}

impl OwnAbs for f64 {
    fn abs(self) -> u32 {
        7
    }
}

fn main() {
    let a: f64 = -1.5;
    let b: f32 = -2.5;
    println!("{} {}", a.abs(), b.abs());
}
