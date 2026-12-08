// kind = "pass"
// stdout = "true 2\ntrue\n1 4\n0 4\n"
// exit = 0
//
// `pop` answers an `Option`: the tag says whether there was an element, and the
// length shrinks by one when one came out. `clear` empties the vector and keeps the
// buffer, which is what the unchanged capacity shows.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    println!("{} {}", v.pop().is_some(), v.len());
    println!("{}", v.pop().is_some());
    println!("{} {}", v.len(), v.capacity());
    v.clear();
    println!("{} {}", v.len(), v.capacity());
}
