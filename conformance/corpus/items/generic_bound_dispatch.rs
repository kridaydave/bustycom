// kind = "pass"
// stdout = "Wrap { v: 3 } 3\ntrue Wrap { v: 1 } false\nWrap { v: 0 }\nfalse\n3\n"
// exit = 0
//
// Builtin traits as generic bounds: `Clone`, `PartialEq`, `PartialOrd`,
// `Default` and `Debug` written on a type parameter, with the calls made
// through the parameter (clone, equality, ordering, default, debug
// formatting), and the derives over a generic struct emitting the same
// bounds on the impl.
// The concrete instantiations are the scalar leaves this build always had;
// the bound is what carries them to a generic receiver.
// ---
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Wrap<T> {
    v: T,
}

fn dup<T: Clone>(x: &T) -> T {
    x.clone()
}

fn same<T: PartialEq>(a: &T, b: &T) -> bool {
    a == b
}

fn show<T: std::fmt::Debug>(x: &T) {
    println!("{:?}", x);
}

fn main() {
    let w = Wrap { v: 3i64 };
    let w2 = w.clone();
    println!("{:?} {}", w2, dup(&w2.v));
    let a = Wrap { v: 1i64 };
    let b = Wrap { v: 1i64 };
    println!("{} {:?} {}", a == b, a, a < b);
    let d: Wrap<i64> = Wrap::default();
    println!("{:?}", d);
    println!("{}", same(&1i64, &2i64));
    show(&3i64);
}
