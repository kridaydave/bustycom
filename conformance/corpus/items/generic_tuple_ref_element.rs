// kind = "pass"
// stdout = "4\n3\n2\n"
// exit = 0
//
// A type parameter in a tuple a reference names. `&(T, u8)` is not a `Ty::RefTo`:
// `ty_of` builds a reference to any element that is not itself an open one as
// `Ty::PrimRef`, and a tuple element is a row of `Ty` — so the reference held the
// row, the row held the parameter, and the walk called `PrimRef` a leaf. Both
// halves of the element path are exercised here: `subst_shape` substitutes the
// element, `subst_ty` does the same for the *instantiation's* parameter type (a
// clone whose parameter type still named the template's `T` read the wrong tuple),
// and `unify_elem`'s own tail unifies the joined types, so a call's `&(i64, u8)`
// meets a signature's `&(T, u8)`. `&(U, T)` is the second member, so neither
// position is special.
// ---
fn second<T: Copy>(p: &(T, u8)) -> u8 { p.1 }
fn swap_second<T: Copy, U: Copy>(p: &(U, T)) -> T { p.1 }

fn main() {
    println!("{}", second(&(9i64, 4u8)));
    println!("{}", swap_second(&(7u8, 3i64)));
    println!("{}", second(&(true, 2u8)));
}
