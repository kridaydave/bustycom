// kind = "pass"
// stdout = "2\n0\n"
// exit = 0
// ---
// heck's `WordMode` is an enum declared *inside* the function that uses it, with
// `#[derive(Clone, Copy, PartialEq)]`, compared with `==` and reassigned each
// step from a `if`/`else if` chain that falls back to the current mode. A local
// type with derived traits, an equality test on it, and a value threaded through
// a loop are the whole of the crate's boundary scanner.
fn scan(s: &str) -> u32 {
    #[derive(Clone, Copy, PartialEq)]
    enum WordMode {
        Boundary,
        Lowercase,
        Uppercase,
    }

    let mut mode = WordMode::Boundary;
    let mut cuts = 0;
    for c in s.chars() {
        let next_mode = if c.is_lowercase() {
            WordMode::Lowercase
        } else if c.is_uppercase() {
            WordMode::Uppercase
        } else {
            mode
        };
        if mode == WordMode::Uppercase && next_mode == WordMode::Lowercase {
            cuts += 1;
        }
        mode = next_mode;
    }
    cuts
}

fn main() {
    println!("{}", scan("XMLHttpRequest"));
    println!("{}", scan("abc"));
}
