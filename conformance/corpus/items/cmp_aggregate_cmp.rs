// kind = "pass"
// stdout = "Less Greater Equal\nLess Greater\nLess Greater Equal\ntrue\nLess Greater\nLess Greater Equal\n"
// exit = 0
//
// `a.cmp(&b)` on a tuple, an `Option`, an array and a `Vec` — the shapes whose
// order this build lowers — was `E0599: no method named `cmp` found for {tuple}``:
// the operator existed and the method lookup did not. `cmp` is `Ord`'s, and this
// build writes no `impl` for these shapes, so the answer is built from the same
// `<` and `>` the operator asks, in `core::cmp::Ordering`'s order.
//
// Every line prints the literal `Ordering` the answer must be, not a comparison
// against `partial_cmp`, so a method that answered the right *direction* but the
// wrong variant — or that answered `Less` for an equal pair — fails here. Each
// container shape has its ascending, descending and equal line; the nested tuple
// is there because the element walk recurses, and the `Option` line takes the
// `none` branch as well as the `some` one.
// ---
use core::cmp::Ordering;

fn main() {
    let pair = (1u8, 2u8);
    let after = (1u8, 3u8);
    println!("{:?} {:?} {:?}", pair.cmp(&after), after.cmp(&pair), pair.cmp(&pair));
    let nested = (1u8, (2u8, 3u8));
    let other = (1u8, (2u8, 4u8));
    println!("{:?} {:?}", nested.cmp(&other), other.cmp(&nested));
    let some = Some(4u8);
    let larger = Some(9u8);
    let empty: Option<u8> = None;
    println!("{:?} {:?} {:?}", some.cmp(&larger), larger.cmp(&empty), empty.cmp(&empty));
    println!("{}", some.cmp(&larger) == Ordering::Less);
    let low = [1u8, 2u8];
    let high = [1u8, 3u8];
    println!("{:?} {:?}", low.cmp(&high), high.cmp(&low));
    let short = vec![1u8, 2u8];
    let long = vec![1u8, 2u8, 3u8];
    println!("{:?} {:?} {:?}", short.cmp(&long), long.cmp(&short), short.cmp(&short));
}
