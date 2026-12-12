// One element past the repeat's own bound: the cheap element, so the refusal is
// the count and not a stack of bytes. A repeat is filled in a loop and is no
// longer held to the 65535 an element-per-node layout needs, so the count this
// case walks past is `MAX_REPEAT_LEN`'s (1048576), not `MAX_ARRAY_LEN`'s.
fn main() {
    let a = [0i8; 1048577];
    println!("{}", a[0]);
}
