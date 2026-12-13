// kind = "pass"
// stdout = "42 42\n43\n84\n10\nbranch 9\n"
// exit = 0
//
// An expression-position `include!` splices a file's single expression where the
// invocation stands: a `const`'s initialiser, a binding, a call's argument, a
// multiplicand, and a block. Before this landing it was refused as an unknown macro.
// ---
const N: i32 = include!("number.rs");

fn plus_one(x: i32) -> i32 {
    x + 1
}

fn main() {
    let value = include!("number.rs");
    println!("{} {}", value, N);
    println!("{}", plus_one(include!("number.rs")));
    println!("{}", include!("number.rs") * 2);
    println!("{}", include!("block.rs"));
    if value > 1 {
        include!("branch.rs");
    }
}
