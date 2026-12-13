// kind = "refuse"
// code = "BUSTY002"
// stdout = "9\n"
// exit = 0
//
// The boundary that stays once the generic element settled: an element address lent
// back out of a `Vec<T>` whose `T` is the caller's. The element is no longer lost -
// the row beside this one pushes through the same `&mut Vec<T>` receiver at three
// element types - but a returned `&T` is a borrow with no `&self` receiver to take
// its lifetime from, so this refuses by name rather than answering with an address
// rustc would have rejected.
// ---
fn first<T>(v: &Vec<T>) -> &T {
    &v[0]
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(9);
    println!("{}", *first(&v));
}
