// kind = "pass"
// stdout = "tiny small large\n10 0 0\n10 10 0\n"
// exit = 0
//
// Literal or-patterns, including the two shapes rustc answers with a lint rather
// than an error: a repeated alternative (`1 | 1`) and an arm a later or-pattern
// already covers (`2` after `1 | 2`). Both compile and both run the first arm
// that matches, which is what the answers here pin.
// ---
fn bucket(n: i32) -> &'static str {
    match n {
        0 | 1 => "tiny",
        2 | 3 | 4 => "small",
        _ => "large",
    }
}

fn repeated(n: i32) -> i32 {
    match n {
        1 | 1 => 10,
        _ => 0,
    }
}

fn shadowed(n: i32) -> i32 {
    match n {
        1 | 2 => 10,
        2 => 20,
        _ => 0,
    }
}

fn main() {
    println!("{} {} {}", bucket(0), bucket(3), bucket(9));
    println!("{} {} {}", repeated(1), repeated(2), repeated(0));
    println!("{} {} {}", shadowed(1), shadowed(2), shadowed(3));
}
