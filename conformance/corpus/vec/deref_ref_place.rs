// kind = "pass"
// stdout = "2 0\n0\n1\n"
// exit = 0
//
// A starred `x` through a `&Vec<u8>`: read as a place (`(*x).len()`), written
// through the borrow (assigning a fresh vector replaces the caller's three words),
// and grown in place (`(*x).push(…)`). Each is the value the reference points at,
// not a copy of it, so the caller sees every change.
// ---
fn count(x: &Vec<u8>) -> usize {
    (*x).len()
}

fn grow(x: &mut Vec<u8>) {
    (*x).push(9u8);
}

fn wipe(x: &mut Vec<u8>) -> usize {
    *x = Vec::new();
    x.len()
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(7u8);
    v.push(8u8);
    println!("{} {}", count(&v), wipe(&mut v));
    println!("{}", v.len());
    grow(&mut v);
    println!("{}", v.len());
}
