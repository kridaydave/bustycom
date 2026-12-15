// kind = "error"
// code = "E0596"
//
// A reference *inside* a reference: `&&mut Option<String>`, read through twice.
// rustc's default binding mode narrows as it peels — the outer `&` is shared, so
// a payload underneath a `&mut` further in binds `&String`, not `&mut String` —
// and `v.push` is therefore `E0596` ("cannot borrow `*v` as mutable, as it is
// behind a `&` reference").
//
// This is the row that keeps the narrowing honest. The build that answers a
// double reference by *widening* — composing the two layers as "mutable if either
// is mutable" — compiles this program and prints `Some("ab!")`, and every other
// row in the family still passes: `expr/match_ref_nested_payload.rs` only calls
// `v.len()`, which a `&String` and a `&mut String` both answer. Nothing but a
// refusal pins the direction, so this case is the direction.
// ---
fn main() {
    let mut text: Option<String> = Some(String::from("ab"));
    let r: &mut Option<String> = &mut text;
    let deeper = &r;
    match deeper {
        Some(v) => v.push('!'),
        None => {}
    }
    println!("{:?}", text);
}
