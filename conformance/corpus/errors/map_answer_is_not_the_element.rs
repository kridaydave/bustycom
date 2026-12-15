// kind = "error"
// code = "E0277"
//
// ---
// The closure answers a *reference* (`|x| &x`) and the collection holds values, so
// `Vec<i64>` cannot be built from an iterator over `&i64`. rustc says `E0277` on
// exactly this ground.
//
// This row exists for one reason: it is the case that a fix to `map`'s closure
// hinting can silently break. If the expected type (the collection's element) were
// imposed on the closure's answer instead of offered to its body, `&x` would be
// read as an `i64` or refused as a plain type mismatch (`E0308`) — a correct
// refusal turned into a wrong one, or worse, a wrong accept. So it must fail here,
// alone, with this code, if someone later makes the expected type win.
fn main() {
    let v = vec![1i64, 2];
    let out: Vec<i64> = v.iter().map(|x| &x).collect();
    println!("{}", out.len());
}
