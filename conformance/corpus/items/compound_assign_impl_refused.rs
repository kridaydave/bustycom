// kind = "refuse"
// stdout = "5\n"
// exit = 0
// code = "BUSTY002"
//
// The shape beside `generic_compound_assign_param.rs`: a struct whose crate wrote
// `BitOrAssign` for it, assigned with the compound bit-or. rustc calls the trait's
// method and prints 5; this build reads the compound form as the plain operator
// followed by an assignment, which is `BitOr` and not the trait the crate
// implemented, so it refuses by name instead of reporting a missing `BitOr` the
// crate never asked for. The refusal is the contract until the compound assignment
// is lowered to the trait's method.
// ---
struct F {
    bits: u32,
}

impl core::ops::BitOrAssign for F {
    fn bitor_assign(&mut self, o: F) {
        self.bits |= o.bits;
    }
}

fn main() {
    let mut f = F { bits: 1 };
    f |= F { bits: 4 };
    println!("{}", f.bits);
}
