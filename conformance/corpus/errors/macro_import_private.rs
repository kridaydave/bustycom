// kind = "error"
// code = "E0603"
// ---
// A macro alias that is not `pub`: `use mac as other;` written in `m` leaves the
// name in `m`, and rustc refuses the import from outside its module as E0603
// rather than reporting it unresolved. Visibility is part of what an import
// re-exports, so the refusal names the privacy.
mod m {
    macro_rules! mac {
        () => {
            7
        };
    }
    use mac as other;
}

use crate::m::other;

fn main() {
    println!("{}", other!());
}
