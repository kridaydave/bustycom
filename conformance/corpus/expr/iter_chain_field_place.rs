// kind = "pass"
// stdout = "1 1 1\n"
// exit = 0
// ---
// One chain, three receivers: a local, a field of a borrowed struct, and a field
// of a mutably borrowed one. All three hand their closure `&OsString` and all
// three collect into `Vec<OsString>`, which is rustc's answer.
//
// The field spellings used to answer `Vec<&OsString>`: a receiver that was not a
// bare name never rooted a chain, so `.iter()` materialised the field into a
// vector of borrows and `map` ran over that, where `x.clone()` selects the
// reference's own `Clone`. The element type was never the difference — a chain
// rooted at a place answers the same as one rooted at a local, and the case keeps
// the three agreeing after #919 closed the shape.
use std::ffi::OsString;

struct S {
    items: Vec<OsString>,
}

fn over_local() -> Vec<OsString> {
    let items: Vec<OsString> = vec![OsString::from("alpha")];
    items.iter().map(|x| x.clone()).collect()
}

fn over_field(s: &S) -> Vec<OsString> {
    s.items.iter().map(|x| x.clone()).collect()
}

fn over_field_mut(s: &mut S) -> Vec<OsString> {
    s.items.iter().map(|x| x.clone()).collect()
}

fn main() {
    let mut s = S { items: vec![OsString::from("beta")] };
    let a = over_local();
    let b = over_field(&s);
    let c = over_field_mut(&mut s);
    println!("{} {} {}", a.len(), b.len(), c.len());
}
