// And in a `while` condition. The parenthesised form `(F { a: 1 }).a` is a struct
// literal in a parenthesised expression, which every head allows, and it compiles.
struct F {
    a: i64,
}

fn main() {
    let mut i = 0;
    while F { a: 1 }.a == 1 {
        i = i + 1;
        if i > 2 {
            break;
        }
    }
    println!("{}", i);
}
