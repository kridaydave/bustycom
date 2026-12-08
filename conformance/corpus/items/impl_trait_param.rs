// kind = "pass"
// stdout = "6\n11\n[marker:3]\n"
// exit = 0
//
// `impl Trait` in parameter position is an anonymous type parameter: the caller
// infers it from the argument, and the bound is what the body may call through.
// Here a closure is called through `impl FnOnce`/`impl FnMut` and a user type is
// formatted through `impl Display`.
// ---
use core::fmt::{self, Display};

struct Marker {
    n: i64,
}

impl Display for Marker {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let _ = write!(f, "marker:{}", self.n);
        core::fmt::Result::Ok(())
    }
}

fn once(f: impl FnOnce() -> i64) -> i64 {
    f()
}

fn twice(mut f: impl FnMut() -> i64) -> i64 {
    f() + f()
}

fn render(value: impl Display) -> String {
    format!("[{}]", value)
}

fn main() {
    println!("{}", once(|| 6));
    let mut step = 4;
    println!("{}", twice(|| {
        step = step + 1;
        step
    }));
    println!("{}", render(Marker { n: 3 }));
}
