// kind = "pass"
// stdout = "21 12\n21 12\n"
// exit = 0
//
// A `#[derive]` on an enum a body declares: the impls the derive writes carry no
// body of their own, so their `clone` and `eq` signatures name the enum from the
// scope of the body that declared it, and the derived equality is callable there.
// ---
fn pick(n: i64) -> i64 {
    #[derive(Clone, Copy, PartialEq)]
    enum Mode {
        Low,
        High,
    }
    let mode = if n > 5 { Mode::High } else { Mode::Low };
    let copy = mode;
    let bonus = match mode {
        Mode::Low => 10,
        Mode::High => 20,
    };
    if copy == Mode::High {
        bonus + 1
    } else {
        bonus + 2
    }
}

fn main() {
    println!("{} {}", pick(9), pick(1));
    println!("{} {}", pick(7), pick(0));
}
