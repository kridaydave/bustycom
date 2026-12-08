// kind = "pass"
// stdout = "2\n3\n11\n12\n101\n"
// exit = 0
//
// A function item is a value of its own zero-sized type; a function pointer is
// one word, and a function item coerces into it where one is expected.
// ---
fn twice(f: fn(i64) -> i64, x: i64) -> i64 {
    f(f(x))
}

fn add_one(x: i64) -> i64 {
    x + 1
}

fn main() {
    let item = add_one;
    println!("{}", item(1));
    println!("{}", twice(add_one, 1));
    let pointer: fn(i64) -> i64 = add_one;
    println!("{}", pointer(10));
    println!("{}", twice(pointer, 10));
    let copy = pointer;
    println!("{}", copy(100));
}
