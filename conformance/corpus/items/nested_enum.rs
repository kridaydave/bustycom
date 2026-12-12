// kind = "pass"
// stdout = "1\n9\n9\n9\n"
// exit = 0
//
// An enum declared inside a function body, with its derives: the name, its
// variants and their `Copy`/`PartialEq` equality resolve in the body that
// declares it, steered by the char case predicates.
// ---
fn classify(c: char) -> i64 {
    #[derive(Clone, Copy, PartialEq)]
    enum WordMode {
        Boundary,
        Lowercase,
        Uppercase,
    }
    let mode = if c.is_lowercase() {
        WordMode::Lowercase
    } else if c.is_uppercase() {
        WordMode::Uppercase
    } else if c.is_alphanumeric() {
        WordMode::Boundary
    } else {
        WordMode::Boundary
    };
    let copy = mode;
    if copy == WordMode::Lowercase {
        match mode {
            WordMode::Boundary => 0,
            WordMode::Lowercase => 1,
            WordMode::Uppercase => 2,
        }
    } else {
        9
    }
}

fn main() {
    println!("{}", classify('a'));
    println!("{}", classify('A'));
    println!("{}", classify('5'));
    println!("{}", classify('_'));
}
