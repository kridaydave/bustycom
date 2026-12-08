// kind = "pass"
// stdout = "11\n5\n5\n"
// exit = 0
//
// A closure body is written in the same generic scope as the body that writes it:
// a type annotation inside it names the item's parameter, a generic call inside a
// closure inside a closure resolves its own argument rather than its parent's, and
// an argument the creating body opens *after* the closure does not take the index
// the closure already used.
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
    let mixed = || {
        let inner = || id(5i64);
        id(true);
        inner()
    };
    println!("{}", mixed());
}
