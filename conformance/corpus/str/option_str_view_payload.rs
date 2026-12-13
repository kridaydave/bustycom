// kind = "pass"
// stdout = "Some(\"hi\") 2\nSome(\"hi\") 2\nNone 0\nSome(\"abc\") 3\nhi\n"
// exit = 0
//
// An `Option<&str>` payload is the string's own two words, so `Some(s)` from a
// `&String` is the same view a `&str` position builds. Answering the argument
// unchanged put the thin reference in a fat payload, and the payload printed as
// `Some("")` — the length read out of the pointer. The control is the length
// beside the value: a right string with a wrong `len()` is a thin pointer
// wearing a fat type.
// ---
fn view(s: &String) -> Option<&str> {
    Some(s)
}

fn length(o: Option<&str>) -> usize {
    match o {
        Some(t) => t.len(),
        None => 0,
    }
}

fn main() {
    let s = String::from("hi");
    let v = view(&s);
    println!("{:?} {}", v, length(v));
    let annotated: Option<&str> = Some(&s);
    println!("{:?} {}", annotated, length(annotated));
    let none: Option<&str> = None;
    println!("{:?} {}", none, length(none));
    let literal = Some("abc");
    println!("{:?} {}", literal, length(literal));
    println!("{}", s);
}
