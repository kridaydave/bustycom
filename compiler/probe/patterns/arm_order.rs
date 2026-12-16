// Arm order decides: a general arm before a specific one shadows it.
fn describe(n: i32) -> &'static str {
    match n {
        0 => "zero",
        _ if n < 0 => "negative",
        1..=9 => "digit",
        _ => "large",
    }
}
fn shadowed(n: i32) -> &'static str {
    match n {
        any => {
            let _ = any;
            "always"
        }
    }
}
fn main() {
    for n in [0, -4, 5, 40] {
        println!("{} {}", n, describe(n));
    }
    println!("{}", shadowed(3));
    let opt: Option<Option<i32>> = Some(None);
    match opt {
        Some(None) => println!("some none"),
        Some(Some(v)) => println!("some {v}"),
        None => println!("none"),
    }
}
