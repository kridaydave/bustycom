// `ref` and `ref mut` bind without moving, and the place stays usable afterwards.
fn main() {
    let mut v = vec![1, 2, 3];
    match v.first() {
        Some(ref n) => println!("first {n}"),
        None => println!("none"),
    }
    if let Some(slot) = v.get_mut(0) {
        *slot += 10;
    }
    let mut counts = (1, 2);
    {
        let (ref mut left, right) = counts;
        *left += 5;
        println!("{right}");
    }
    println!("{:?} {:?}", v, counts);
    let pair = (String::from("k"), 7);
    let (ref k, ref n) = pair;
    println!("{} {}", k, n);
    println!("{} {}", pair.0, pair.1);
}
