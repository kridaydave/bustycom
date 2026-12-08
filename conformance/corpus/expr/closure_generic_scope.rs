// kind = "pass"
// stdout = "11\n5\n"
// exit = 0
//
// A closure body is written in the same generic scope as the body that writes it:
// a type annotation inside it names the item's parameter, and a generic call inside
// a closure inside a closure resolves its own argument rather than its parent's.
// ---
fn id<T>(x: T) -> T {
    x
}

fn go<T>(t: T) -> T {
    let pass = || {
        let y: T = t;
        y
    };
    pass()
}

fn main() {
    println!("{}", go(11i64));
    let outer = || {
        let inner = || id(5i64);
        inner()
    };
    println!("{}", outer());
}
