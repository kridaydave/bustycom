// Slice patterns with a rest, tuple patterns with `..`, and a nested one.
fn main() {
    let items = [1, 2, 3, 4, 5];
    match &items[..] {
        [first, .., last] => println!("{} {}", first, last),
        [only] => println!("only {only}"),
        [] => println!("empty"),
    }
    match &items[..3] {
        [a, b] => println!("two {a} {b}"),
        [a, ..] => println!("starts {a}"),
        _ => println!("none"),
    }
    let quad = (1, (2, 3), 4);
    let (head, ..) = quad;
    let (_, (mid, tail), _) = quad;
    println!("{} {} {}", head, mid, tail);
}
