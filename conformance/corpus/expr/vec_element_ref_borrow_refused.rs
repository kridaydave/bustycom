// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// The boundary that was once left standing on a settled generic element: an element
// address lent back out of a `Vec<T>` whose `T` is the caller's. It refused because a
// returned `&T` was a claim the signature had to make and this one names no source.
// The claim was the over-strict half: rustc accepts it, the element lives in the
// caller's vector and `&v[0]` is an address into it, so registration now reads the
// source the body proves — `&v[0]` over a place is the element's address — and the
// row compiles and prints rustc's bytes. Promoted from `refuse` when that rule was
// narrowed; the borrow it hands back is still checked where it is taken.
// ---
fn first<T>(v: &Vec<T>) -> &T {
    &v[0]
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(9);
    println!("{}", *first(&v));
}
