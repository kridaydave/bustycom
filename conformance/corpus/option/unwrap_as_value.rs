// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `Option::unwrap` used as a function item, passed to an `FnOnce(Option<u32>) -> u32`
// parameter. syn writes `.map(Option::unwrap)` in `impl Parse for TraitBound`.
// ---
fn apply<F: FnOnce(Option<u32>) -> u32>(f: F, v: Option<u32>) -> u32 {
    f(v)
}

fn main() {
    println!("{}", apply(Option::unwrap, Some(7)));
}
