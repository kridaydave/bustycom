// kind = "error"
// code = "E0499"
//
// A `&mut` under one more `&` is still an exclusive borrow of `m`: `&&mut m` is
// `&(&mut m)`, and rustc's borrow checker sees the inner loan through the reference
// value it points at. The loan is held by `d` and is live at the second borrow,
// because `d` is printed after it — rustc's E0499 at the second `&mut m`, naming
// `m`. Without the loan recorded at that depth, `let d = &&mut m; let e = &mut m;`
// was two borrows this build ran, and `*e = 7` then wrote through a reference whose
// promise of exclusivity the first borrow had already broken.
// ---
fn main() {
    let mut m = 1u8;
    let d = &&mut m;
    let e = &mut m;
    *e = 7;
    println!("{}", d);
}
