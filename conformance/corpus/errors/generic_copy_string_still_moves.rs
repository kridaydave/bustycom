// kind = "error"
// code = "E0382"
//
// The other direction of the same rule, and the one that must not move: a `Copy`
// derive on a generic struct is conditional on the parameter, so `Pair<String>` is
// not `Copy` and reading it twice hands one buffer to two owners. Asking the copy
// question at the settled argument must still answer "no" here — if this case ever
// goes green, the rule over-accepted.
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
