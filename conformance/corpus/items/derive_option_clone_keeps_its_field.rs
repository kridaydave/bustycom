// kind = "pass"
// stdout = "true true\ntrue true\ntrue true\n"
// exit = 0
//
// `#[derive(Clone)]` over an `Option` field keeps the field it cloned. The
// expansion matched the field's own place (`match self.counted { … }`), and a
// `match` whose scrutinee is a place read the payload out of it and left the field
// empty — `S { v: Some(7) }.clone()` answered `None` for **both** the source and
// the copy, so a value did not equal its own clone and nothing said so. The walk now
// matches through a reference bound to a local, which borrows the payload instead
// of reading it out.
//
// Three payloads are here because they were three different failures: a number
// (silently emptied), a `String` (refused, `E0507`, because a `String` is not
// copied out of a reference), and a struct of this crate's own (emptied the same
// way as the number). The last line is the `None` copy, which must stay `None`.
// ---
#[derive(Clone, PartialEq)]
struct Inner {
    n: u64,
}

#[derive(Clone, PartialEq)]
struct Holder {
    counted: Option<u64>,
    text: Option<String>,
    inner: Option<Inner>,
}

fn main() {
    let a = Holder { counted: Some(7), text: Some(String::from("x")), inner: Some(Inner { n: 3 }) };
    let b = a.clone();
    println!("{} {}", a == b, b.counted.is_some());
    println!("{} {}", b.text.is_some(), b.inner.is_some());
    let empty = Holder { counted: None, text: None, inner: None };
    let copy = empty.clone();
    println!("{} {}", copy == empty, copy.text.is_none());
}
