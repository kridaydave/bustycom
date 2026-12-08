// kind = "pass"
// stdout = "0 0\n3 4\n4 4\n11 20 40\n"
// exit = 0
//
// The shortest vector program: an empty one has no buffer and no capacity, the
// third push allocates, the growth is `std`'s (four elements for a `i64`), and an
// index write lands where the read expects it.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    println!("{} {}", v.len(), v.capacity());
    v.push(10);
    v.push(20);
    v.push(30);
    println!("{} {}", v.len(), v.capacity());
    v.push(40);
    println!("{} {}", v.len(), v.capacity());
    v[0] = 11;
    println!("{} {} {}", v[0], v[1], v[3]);
}
