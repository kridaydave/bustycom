// kind = "pass"
// stdout = "[1, 2, 3]\n[true, false, true] [true, false]\n[65, 66]\n0 0\n"
// exit = 0
//
// `v.clone()`: rustc's `impl<T: Clone> Clone for Vec<T>` allocates a fresh
// buffer and clones each element into it. For an element whose bytes are its
// whole value the clone is a byte copy of the block, and the copy owns its own
// buffer — mutating the original after the clone leaves the copy alone.
// ---
fn main() {
    let a = vec![1i64, 2, 3];
    let b = a.clone();
    println!("{:?}", b);
    let mut flags = vec![true, false];
    let c = flags.clone();
    flags.push(true);
    println!("{:?} {:?}", flags, c);
    let bytes: Vec<u8> = vec![65, 66];
    let d = bytes.clone();
    println!("{:?}", d);
    let empty: Vec<i64> = Vec::new();
    let e = empty.clone();
    println!("{} {}", e.len(), e.capacity());
}
