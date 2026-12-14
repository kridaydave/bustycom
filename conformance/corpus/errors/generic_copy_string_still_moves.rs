// kind = "error"
// code = "E0382"
//
// The guard for #719's rule, written as its own case because the case that proves the
// feature cannot see this direction: a `Copy` bound on an impl is **conditional on the
// parameter**, so `Pair<String>` is not `Copy`, and reading the binding twice hands one
// buffer to two owners. If this row ever goes green, the rule over-accepted and the
// double free it prevents is live.
// ---
#[derive(Clone, Copy)]
struct Pair<V> {
    v: V,
}

fn main() {
    let a = Pair { v: String::from("x") };
    let b = a;
    println!("{} {}", a.v, b.v);
}
