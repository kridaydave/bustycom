// kind = "pass"
// stdout = "3\ntrue\n"
// exit = 0
//
// A type parameter in a tuple's element slot. A tuple is a row of `Ty` rather than
// an `ElemTy`, and `subst_ty` already walked it — but the type a body is checked in
// is built by `subst_shape`, which had no tuple arm at all, so
// `fn first_of<T: Copy>(p: (T, u8)) -> T` was refused as "expected `{type
// parameter}`, found `i64`". The row is re-interned from the substituted members,
// so `(i64, u8)` and `(bool, u8)` are two rows rather than one template.
// ---
fn first_of<T: Copy>(p: (T, u8)) -> T { p.0 }

fn main() {
    println!("{}", first_of((3i64, 4u8)));
    println!("{}", first_of((true, 9u8)));
}
