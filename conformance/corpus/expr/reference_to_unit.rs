// kind = "pass"
// stdout = "15 6 6\n"
// exit = 0
//
// A reference to the unit type. `()` is a sized type with no bytes, so a reference
// to one is a word like any other thin reference: never loaded from and never
// stored to, handing out the type's own alignment as the dangling constant. The
// shapes here are the type (`&()` and `&mut ()` written in a signature and as a
// struct field), the value (a `&()` temporary bound to a name), the parameter
// (`take(&u)`, and a `&mut` write through the borrow), the return (a function
// answering `&'static ()` out of a `&()`), the starred read, a generic item
// instantiated at the unit type — what anyhow's `Ref<'_, ()>` reduces to — and a
// `&self` receiver on an impl written for `()`. This build refused every one of
// them ("a reference to `()` (a reference here is to a struct, an enum, or a
// number)"): `()` is a sized type with no bytes, so the reference needs no
// storage behind it, only a word that is never loaded or stored through.
// ---
fn take(r: &()) -> u32 {
    let _ = r;
    7
}

fn take_mut(r: &mut ()) -> u32 {
    let _ = r;
    8
}

fn same<'a>(r: &'a mut ()) -> &'a mut () {
    r
}

fn empty() -> &'static () {
    &()
}

struct Pair<'a> {
    a: &'a (),
    b: &'a mut (),
}

struct Wrap<'a, T> {
    r: &'a T,
}

fn count<T>(_t: &T) -> u32 {
    3
}

trait Show {
    fn show(&self) -> u32;
}

impl Show for () {
    fn show(&self) -> u32 {
        5
    }
}

fn main() {
    let u = ();
    let mut m = ();
    let r = &u;
    let rm = &mut m;
    *rm = ();
    let d = *r;
    let _ = d;
    let p = Pair { a: &u, b: same(&mut m) };
    let _ = p.a;
    let w = Wrap { r: &u };
    let _ = w.r;
    let temp: &() = &();
    let _ = temp;
    let e = empty();
    let _ = e;
    println!("{} {} {}", take(r) + take_mut(p.b), count(&u) + count(&m), u.show() + 1);
}
