// `@` bindings, range, or-patterns and a guard over a `Vec` loop (the array loop is refused).
fn main() {
    for n in vec![1, 5, 9, 12] {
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
