// kind = "error"
// code = "E0204"
//
// The `Copy` fence under `Option<Box<T>>`: a box owns its block, so a struct whose
// field is an `Option<Box<T>>` is not `Copy`, and `#[derive(Copy)]` on one is
// rustc's E0204.
//
// This case exists because the rung that made `Option<Box<T>>` layout-able left the
// copy check answering `Copy` for any payload that was not a struct — the arm asked
// `ElemTy::Adt` and answered `Copy` for everything else — so the derive was accepted
// and `let b = a;` made two owners of one block, released twice. `Option<String>` and
// `Option<Vec<T>>` were already wrong in the same arm and are refused with it, which
// is why the sentence lists all three.
//
// The answer is the field's own: rustc refuses the impl at the field, and so does
// this build, before any body runs. The last statement reads both owners so the
// accepted shape was observably wrong, not merely accepted.
// ---
#[derive(Clone, Copy)]
struct Last {
    last: Option<Box<u32>>,
}

fn main() {
    let a = Last { last: Some(Box::new(7u32)) };
    let b = a;
    println!("{} {}", a.last.is_some(), b.last.is_some());
}
