// A reference is fundamental, so it is local only when its pointee is, and `str` is
// not: `impl Copy for &'static str` is rustc's E0117.
impl Copy for &'static str {}

fn main() {
    println!("{}", 1);
}
