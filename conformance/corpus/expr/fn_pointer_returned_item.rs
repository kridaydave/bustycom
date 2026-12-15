// kind = "pass"
// stdout = "8\n3\n6\n"
// exit = 0
//
// A body whose own value is a function item's address returns it in its `ret`
// with no statement in between: `double_pointer` hands out `double` itself, and
// `increment_pointer` returns a value it took in. rustc prints `8`, `3` and `6`;
// a build that reads a body's statements for the addresses it must declare and
// never its terminator names a symbol it never declares, which is the module its
// own reader lowers and an LLVM parser refuses.
// ---
fn double(x: i32) -> i32 {
    x * 2
}

fn increment(x: i32) -> i32 {
    x + 1
}

fn double_pointer() -> fn(i32) -> i32 {
    double
}

fn increment_pointer() -> fn(i32) -> i32 {
    increment
}

fn pick(add: bool) -> fn(i32) -> i32 {
    if add {
        increment
    } else {
        double
    }
}

fn main() {
    let a = double_pointer();
    let b = increment_pointer();
    println!("{}", a(4));
    println!("{}", b(2));
    println!("{}", pick(false)(3));
}
