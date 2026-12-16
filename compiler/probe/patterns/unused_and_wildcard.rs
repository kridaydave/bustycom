// Bindings a program declares and never reads, and a wildcard that swallows a payload.
struct Pair(i32, i32);
fn main() {
    let Pair(first, _second) = Pair(1, 2);
    println!("{first}");
    let (a, b, c) = (1, 2, 3);
    let _ = (a, c);
    println!("{b}");
    match Some(String::from("gone")) {
        Some(_) => println!("had one"),
        None => println!("had none"),
    }
    let _unused = 99;
    match 4 {
        _first => println!("default"),
    }
}
