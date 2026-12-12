// kind = "pass"
// stdout = "21\n"
// exit = 0
//
// A loop over a borrowed sequence binds the item by reference, which is rustc's
// answer: a vector behind an ampersand, a vector's own iter method and an array
// behind an ampersand all yield a reference to the element, so reading through it
// with a star and adding it to a number are the two shapes a caller writes. The
// sums are six, six and nine.
// ---
fn main() {
    let v = vec![1, 2, 3];
    let a = [4, 5];
    let mut total = 0;
    for x in &v {
        total += *x;
    }
    for y in v.iter() {
        total += y;
    }
    for z in &a {
        total += *z;
    }
    println!("{}", total);
}
