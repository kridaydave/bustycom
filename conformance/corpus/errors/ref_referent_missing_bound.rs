// kind = "error"
// code = "E0277"
//
// `&String` against `&T` with `T` bounded by a trait only `str` implements:
// rustc infers `T` from the argument (`T` is `String`, not `str`) and refuses the
// bound, and this build answers the same way.
//
// The shape read the other way round for a while, as a `T`-is-`str` reduction —
// the note it came from said rustc accepts it. rustc does not: `T` is inferred
// from the referent, and a `&T` parameter reaches `str` only through the `?Sized`
// call the compiler cannot make here. The reported code and message matching
// rustc's is the point of this case.
// ---
trait Tr {
    type Owned;
    fn own(&self) -> Self::Owned;
}

impl Tr for str {
    type Owned = String;
    fn own(&self) -> String {
        String::from(self)
    }
}

fn need<T: ?Sized + Tr>(t: &T) -> T::Owned {
    t.own()
}

fn main() {
    let s = String::from("x");
    println!("{}", need(&s));
}
