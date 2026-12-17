// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The sealed-trait pattern serde_json, serde and most writer traits are written
// in: a public trait whose supertrait is a private module's `Sealed`, and an impl
// of that supertrait for `&T` so a reference to any sealed type is sealed too.
//
// Two obligations come out of one crate here and both were unsatisfied: the
// blanket `impl<T: ?Sized> Sealed for &T` had to answer `&i64: Sealed` for the
// `impl<T> Index for &T` header below, and `Index`'s own supertrait obligation is
// asked of that same reference subject. A blanket impl whose self type is a
// reference is a shape the impl matcher read only for `&struct`, so every one of
// these answered "not satisfied" on a program rustc runs.
// ---
mod private {
    pub trait Sealed {}
    impl<T: ?Sized> Sealed for &T {}
    impl Sealed for i64 {}
}

trait Index: private::Sealed {
    fn idx(&self) -> i64;
}

impl Index for i64 {
    fn idx(&self) -> i64 {
        *self
    }
}

impl<T> Index for &T
where
    T: ?Sized + Index,
{
    fn idx(&self) -> i64 {
        (**self).idx() + 1
    }
}

fn main() {
    println!("{}", (&7i64).idx());
}
