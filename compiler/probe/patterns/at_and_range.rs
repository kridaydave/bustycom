// `@` bindings, range patterns, or-patterns and a guarded arm, each printing the binding.
fn main() {
    for n in [1, 5, 9, 12] {
        let label = match n {
            small @ 1..=3 => format!("small {small}"),
            4 | 5 | 6 => String::from("middle"),
            big if big > 10 => format!("big {big}"),
            other => format!("plain {other}"),
        };
        println!("{label}");
    }
    match 7 {
        n @ 5..=8 => println!("caught {n}"),
        _ => println!("missed"),
    }
}
