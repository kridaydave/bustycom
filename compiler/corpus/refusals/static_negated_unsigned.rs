// rustc's E0600: negation is signed arithmetic, and this build refuses it at the
// `static` as it already did at the `const`.
static B: u32 = -1;

fn main() {
    println!("{}", B);
}
