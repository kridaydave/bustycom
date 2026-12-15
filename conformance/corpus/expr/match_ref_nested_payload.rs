// kind = "pass"
// stdout = "Some(Some(2))\ntwice 4\nguarded 2\n"
// exit = 0
//
// TLDR: the default binding mode follows the references down — a payload inside a
// payload, and a reference inside a reference, keep the mutability of the borrow
// they were read through.
//
// `Some(Some(n))` over `&mut Option<Option<i64>>` reads the outer payload, then
// the inner one, and both are read through the same `&mut`: the write through
// `*n` prints `Some(Some(2))`. `&&mut Option<String>` is read through twice — the shared
// reference outside and the mutable one inside — and rustc's rule is that the
// mode only narrows, so the payload binds `&String` and `v.len()` is the shared
// read. The guard is the last form: it is checked after the bindings are made, so
// a `&mut` payload is already a `&mut i64` there.
//
// Before the fix each of these was `E0614` (a copied payload bound by value) or
// `E0308` (a nested reference the checker stopped reading at). `&Some(1)` — a
// borrow of a temporary — is a separate refusal this case does not exercise.
// ---
fn main() {
    let mut oo: Option<Option<i64>> = Some(Some(1));
    match &mut oo {
        Some(Some(n)) => *n += 1,
        _ => {}
    }
    println!("{:?}", oo);

    let mut text: Option<String> = Some(String::from("deep"));
    let r: &mut Option<String> = &mut text;
    let deeper = &r;
    match deeper {
        Some(v) => println!("twice {}", v.len()),
        None => println!("twice none"),
    }

    let mut slot: Option<i64> = Some(2);
    match &mut slot {
        Some(n) if *n > 1 => println!("guarded {}", *n),
        Some(_) => println!("small"),
        None => println!("none"),
    }
}
