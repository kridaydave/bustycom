// kind = "error"
// code = "E0382"
//
// A wildcard `let` over a *value* keeps the moves the value's evaluation makes:
// `take(p)` moves `p`, and reading `p` afterwards is rustc's "use of moved value".
// The wildcard itself binds nothing, which is not the same as the statement moving
// nothing.
// ---
struct P {
    v: i64,
}

fn take(p: P) -> i64 {
    p.v
}

fn main() {
    let p = P { v: 1 };
    let _ = take(p);
    println!("{}", p.v);
}
