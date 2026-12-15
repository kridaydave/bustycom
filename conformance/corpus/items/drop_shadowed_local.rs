// kind = "pass"
// stdout = "inner 2\ndrop 2\nouter 1\nbody 3\ndrop 3\ndrop 1\n"
// exit = 0
//
// A `let` that reuses a live name is a new local, not an assignment: the binding
// it shadows stays alive with its own value for the rest of its own scope. The
// block's second `d` therefore releases at the closing brace while the outer first
// `d` is still the one `outer` reads, and the crate root's third `d` does not
// release the first early — `drop 3` then `drop 1` at the end of `main`.
//
// A scope map keyed by name, where the second `let` overwrites the first, prints
// `drop 1` before `body` and cannot print `outer 1` at all.
// ---
struct D(i64);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let d = D(1);
    {
        let d = D(2);
        println!("inner {}", d.0);
    }
    println!("outer {}", d.0);
    let d = D(3);
    println!("body {}", d.0);
}
