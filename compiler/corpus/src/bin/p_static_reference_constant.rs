// A `static` holding a reference to a constant: rustc promotes the value out of
// the temporary it was written in, and this build places it in read-only data, so
// the reference is a value and not a slot in a body. `&7` was the refusal this
// replaces; `&["alpha", "beta"]` is the same mechanism one aggregate further, and
// it is the shape serde_core's `variant_identifier!` writes.
static ONE: &i32 = &7;
static NAMES: &[&str] = &["alpha", "beta"];
static NUMS: &[i64] = &[4, 5, 6];

fn main() {
    println!("{}", ONE);
    println!("{} {}", NAMES[0], NAMES[1]);
    println!("{} {}", NUMS[0], NUMS[2]);
}
