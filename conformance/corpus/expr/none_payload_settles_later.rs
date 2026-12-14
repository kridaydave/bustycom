// kind = "pass"
// stdout = "Some(3) false\n22774453838368691933757882222884355840\nSome(\"hi\")\n"
// exit = 0
//
// `None` with nothing to expect is rustc's fresh variable, not a refusal: the
// payload takes its type from the place the binding is used. Three widths, because
// a payload var that guessed would answer the first one — an integer — and be wrong
// on the other two: `usize` from a later `Some(i)`, a `u128` wider than an address,
// and `&str` for an element no integer fallback can hold. clap_lex 1.1.2's
// `is_number` opens with a `position_of_e` bound to `None`, which master refuses
// with E0282 at `lib.rs:498`.
// ---
fn main() {
    let mut p = None;
    p = Some(3usize);
    println!("{:?} {}", p, p.is_none());

    let mut wide = None;
    wide = Some(0x1122334455667788_99aabbccddeeff00u128);
    match wide {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }

    let mut text = None;
    text = Some("hi");
    println!("{:?}", text);
}
