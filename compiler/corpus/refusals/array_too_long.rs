// The bound reached through an annotation, which is refused before the repeat
// that follows it is read: `let a: [i64; 2000000]` names a type this build will not
// lay out, and llc dies in instruction selection at 65536 elements.
fn main() {
    let a: [i64; 2000000] = [0; 2000000];
    println!("{}", a[0]);
}
