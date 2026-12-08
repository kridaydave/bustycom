// kind = "error"
// code = "E0382"
//
// A call of a parameter inside a closure body is decided by the bound the item
// declared for it: `x: T` with `T: FnOnce` is consumed by the first call, so the
// second is a use of a moved value — the substitution of `T` with the closure
// passed in does not make it `Copy`.
// ---
fn go<T: FnOnce()>(t: T) {
    let c = |x: T| {
        x();
        x();
    };
    c(t);
}

fn main() {
    go(|| {
        println!("hi");
    });
}
