// kind = "pass"
// stdout = "payload\nnested\n4\nneither\n"
// exit = 0
//
// The same reading one position further in: a `None` that is a variant's payload
// (`E::A(None)`, `Some(None)`) and one that is a tuple element behind a `&`
// (`(&a, &b)`), which the pattern reads through the binding mode. Read as
// bindings, the first two matched every payload and the third could not be read
// at all; as patterns they are the tag each one names.
// ---
enum E {
    A(Option<u8>),
    B,
}

fn main() {
    let e = E::A(None);
    match e {
        E::A(None) => println!("payload"),
        E::A(Some(n)) => println!("{}", n),
        E::B => println!("b"),
    }
    let o: Option<Option<u8>> = Some(None);
    match o {
        Some(None) => println!("nested"),
        Some(Some(n)) => println!("{}", n),
        None => println!("outer none"),
    }
    let a: Option<u8> = None;
    let b: Option<u8> = Some(4);
    match (&a, &b) {
        (None, Some(n)) => println!("{}", n),
        _ => println!("no"),
    }
    match (&b, &a) {
        (None, _) => println!("some"),
        _ => println!("neither"),
    }
}
