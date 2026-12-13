// rustc promotes `&7` to a constant with an address. This build places a byte
// literal's bytes in read-only data and nothing else, so a static holding a
// reference to a number would point at a slot in a body that does not outlive it.
static N: &i32 = &7;

fn main() {
    println!("{}", N);
}
