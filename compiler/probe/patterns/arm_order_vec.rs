// Arm order and a guard that falls through, over a `Vec` loop.
fn describe(n: i32) -> &'static str {
    match n {
        0 => "zero",
        _ if n < 0 => "negative",
        1..=9 => "digit",
        _ => "large",
    }
}
fn main() {
    for n in vec![0, -4, 5, 40] {
        println!("{} {}", n, describe(n));
    }
    let nested: Option<Option<i32>> = Some(None);
    match nested {
        Some(None) => println!("some none"),
        Some(Some(v)) => println!("some {v}"),
        None => println!("none"),
    }
}
