// kind = "pass"
// stdout = "primary\nsmall 0\nsmall 1\nstop 2\n"
// exit = 0
//
// `if let` and `while let` are the `match` they lower to, so the or-pattern is
// the arm's: `if let Color::Red | Color::Green` takes the `then` branch from
// either alternative, and `while let 0 | 1` keeps looping while either literal
// matches.
// ---
enum Color {
    Red,
    Green,
    Blue,
}

fn main() {
    let c = Color::Red;
    if let Color::Red | Color::Green = c {
        println!("primary");
    } else {
        println!("other");
    }
    let mut n = 0;
    while let 0 | 1 = n {
        println!("small {}", n);
        n += 1;
    }
    println!("stop {}", n);
}
