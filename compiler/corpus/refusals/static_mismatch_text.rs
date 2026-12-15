// The same rule with a type no coercion reaches: a `&str` initialiser for a `static`
// declared `i64` is E0308 rather than the internal-invariant code.
static D: i64 = "text";

fn main() {
    println!("{}", D);
}
