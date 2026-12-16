// kind = "pass"
// stdout = "alpha beta 2\n5 7 3\n9 z\n1\n"
// exit = 0
// ---
// A module-level `const` whose type is a reference: `const NAMES: &[&str] =
// &["alpha", "beta"]` has no storage of its own, and rustc promotes a copy of its
// value into read-only data at every use. Read in a body it was `constant
// expression required: a reference to a temporary`, and the cure is the one the
// `static` case already takes — place the value and read its address. Both reads
// below must be the *same* address (`as_ptr()` prints 1), which a slot in the frame
// would not give.
const NAMES: &[&str] = &["alpha", "beta"];
const NUMS: &[i64] = &[5, 6, 7];
const ONE: &i32 = &9;
const LETTER: &char = &'z';

fn main() {
    println!("{} {} {}", NAMES[0], NAMES[1], NAMES.len());
    println!("{} {} {}", NUMS[0], NUMS[2], NUMS.len());
    println!("{} {}", ONE, LETTER);
    let a = NAMES;
    let b = NAMES;
    println!("{}", (a.as_ptr() == b.as_ptr()) as i32);
}
