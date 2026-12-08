// kind = "error"
// code = "E0425"
//
// A format literal one transcriber wrote and forwarded to a macro it calls. rustc
// keeps the literal's syntax context, so `x` resolves where the *outer* macro was
// defined and the caller's local is invisible: `E0425`. This build refuses it under
// the same code rather than resolving the caller's `x`.
// ---
macro_rules! inner {
    ($s:literal) => {
        println!($s)
    };
}

macro_rules! outer {
    () => {
        inner!("{x}")
    };
}

fn main() {
    let x = 9i64;
    outer!();
}
