// Blocks as values, blocks that shadow, and a function whose value is its tail
// expression rather than a `return`.
fn tail_value(a: i32, b: i32) -> i32 {
    a + b
}

fn through_blocks(n: i32) -> i32 {
    let base = {
        let inner = n * 2;
        inner + 1
    };
    let bumped = {
        let base = base + 10;
        base
    };
    bumped
}

fn main() {
    println!("{}", tail_value(3, 4));
    println!("{}", through_blocks(5));
    let x = { 1 };
    let y = { let z = 2; z * 3 };
    println!("{} {}", x, y);
    // A literal whose bytes are not ASCII: the constant's length is in bytes and
    // its body is escaped, so this is a check of the escaping, not of the text.
    println!("caf\u{e9} \u{263A} {}", 7);
    let inner = 1;
    let shadowed = {
        println!("{}", inner);
        99
    };
    println!("{}", shadowed);
}
