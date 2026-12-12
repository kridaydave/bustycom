// kind = "error"
// code = "E0382"
//
// The plain form of the case beside it: a generic body that reads its parameter
// twice with no operator involved. rustc refuses the body itself, before any
// instantiation, because `T` declares no `Copy`; this build checks a body at the
// instantiation it became, where a `u8` argument would copy, so the reuse is
// counted on the source instead — two occurrences of the name are one value read
// as two owners.
// ---
fn twice<T>(a: T) -> T {
    let x = a;
    a
}

fn main() {
    println!("{}", twice(5u8));
}
