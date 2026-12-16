// kind = "error"
// code = "E0596"
// ---
// `ref mut` under a shared reference is rustc's E0596: the default binding mode
// of a `&S` scrutinee is `&`, and an explicit `ref mut` asks for a write through
// a reference that does not give one. rustc names the field (`cannot borrow
// `r.a` as mutable, as it is behind a `&` reference`); this build names the
// reference the place starts at, with the same code and the same rule.
//
// rustc reports two errors for this program under edition 2024: the migration
// error `cannot explicitly borrow within an implicitly-borrowing pattern`, which
// carries no code, and `E0596` itself. The corpus compares codes, so this row
// pins the one it can be compared on, and the migration error is not a fact about
// this program's types — a `&mut` scrutinee makes the same binding legal.
//
// A `&mut` scrutinee written as `match &mut w { S { ref mut a } => … }` is the
// same migration error in rustc, so the direction that must keep compiling is the
// implicit one: `expr/match_ref_mut_payload.rs` covers it.
struct S {
    a: i32,
}

fn main() {
    let mut s = S { a: 1 };
    let r = &s;
    match r {
        S { a: ref mut x } => {
            *x += 1;
        }
    }
    println!("{}", s.a);
}
