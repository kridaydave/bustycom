// kind = "pass"
// stdout = "6\n3\n"
// exit = 0
//
// A closure answering a reference is a legal chain when the consumer accepts the
// reference: `impl Sum<&i64> for i64` exists in std, so `map(|p| &p.x).sum()`
// compiles in rustc and must compile here. This build carries the pointee by
// value, which is the same number — the chain is not where a reference answer is
// refused (a `collect` into the value's own type is: see
// iter_map_ref_into_value_refused.rs).
// ---
struct P {
    x: i64,
}

fn main() {
    let v = vec![P { x: 1 }, P { x: 2 }, P { x: 3 }];
    let total: i64 = v.iter().map(|p| &p.x).sum();
    println!("{}", total);
    println!("{}", v.iter().map(|p| &p.x).count());
}
