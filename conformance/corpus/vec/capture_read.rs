// kind = "pass"
// stdout = "2 2\n4\n2\n"
// exit = 0
// ---
// A closure reading a captured vector reads the environment's copy of its three
// words, not an empty frame slot of the shim: `len`, `capacity` and an index all
// have to agree with the vector outside the closure.
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    let len = || v.len();
    println!("{} {}", v.len(), len());
    let room = || v.capacity();
    println!("{}", room());
    let second = || v[1];
    println!("{}", second());
}
