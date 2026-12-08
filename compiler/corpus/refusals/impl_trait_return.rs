// `impl Trait` in return position names a hidden type the caller may not write,
// which is a type this build has none of: the caller would have to carry the
// anonymous type out of the call and every phase would have to name it.
fn make() -> impl FnOnce() -> i64 {
    || 5
}

fn main() {
    println!("{}", make()());
}
