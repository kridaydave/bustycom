// kind = "pass"
// stdout = "break true\ncontinue 7\n"
// exit = 0
// notes = "`core::ops::ControlFlow` is a two-variant enum whose `Continue` is the first variant, so a match on both arms answers the arm the value was built with."
// ---
//
// `syn`'s `classify.rs` walks a path with `ControlFlow`, so the type has to exist
// with rustc's two variants in rustc's order. The first line is the arm a
// `Break(true)` reaches and the second the arm a `Continue(7)` does; an enum with
// the variants the other way round would reach the wrong arm for both.
use core::ops::ControlFlow;

fn walk(n: u8) -> ControlFlow<bool, u8> {
    if n == 0 {
        ControlFlow::Break(true)
    } else {
        ControlFlow::Continue(n)
    }
}

fn main() {
    match walk(0) {
        ControlFlow::Break(flag) => println!("break {flag}"),
        ControlFlow::Continue(n) => println!("continue {n}"),
    }
    match walk(7) {
        ControlFlow::Break(flag) => println!("break {flag}"),
        ControlFlow::Continue(n) => println!("continue {n}"),
    }
}
