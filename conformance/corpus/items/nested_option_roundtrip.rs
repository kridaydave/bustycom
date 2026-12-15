// kind = "pass"
// stdout = "Some(Some(7)) Some(None) None\ntrue true false\n7\n-1\ndone\n"
// exit = 0
//
// TLDR: `Option<Option<T>>` is a type — built, tagged, read and printed — where it
// used to be refused by name.
//
// An `Option`'s payload was an `ElemTy`, and an `Option` is not an element, so the
// resolver answered "an option's payload is a number, a bool, a struct or an enum"
// for every nested one. The payload is now held the way a vector element already
// was, by a row in the store's pointee table, and the layout walk reads that row:
// the value is `{ i1, { i1, T } }`, a tag beside a tag beside a payload.
//
// All three tags are here because they are three different paths through the drop
// and the printer: `Some(Some(_))` carries a payload, `Some(None)` carries an
// empty inner option, `None` carries nothing. `unwrap` twice over each says the
// bytes survived the round trip, and `{:?}` is the nested `Some(` inside
// `Some(`.
// ---
fn main() {
    let a: Option<Option<i32>> = Some(Some(7));
    let b: Option<Option<i32>> = Some(None);
    let c: Option<Option<i32>> = None;
    println!("{:?} {:?} {:?}", a, b, c);
    println!("{} {} {}", a.is_some(), b.is_some(), c.is_some());
    println!("{}", a.unwrap().unwrap_or(-1));
    println!("{}", b.unwrap().unwrap_or(-1));
    println!("done");
}
