// Refused by name. (rustc compiles this: the index is evaluated once.)
//
// A compound assignment whose place reads a call: the desugaring this build
// writes, `a[i] op= b` to `a[i] = a[i] op b`, would evaluate the call twice where
// rustc evaluates it once, so the shape is refused rather than made to differ.
fn index_of() -> usize {
    1
}

fn main() {
    let mut slots = [1u64, 2, 3];
    slots[index_of()] += 10;
    println!("{}", slots[1]);
}
