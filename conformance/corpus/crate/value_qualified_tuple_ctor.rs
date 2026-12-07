// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// A tuple struct's constructor is a function item under any spelling, so the
// qualified path refuses by name the way the bare one does rather than with a
// "cannot find value" error.
// ---
mod m {
    pub struct T(pub i32);
}

fn main() {
    let _g = m::T;
}
