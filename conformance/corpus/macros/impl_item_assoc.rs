// kind = "pass"
// stdout = "9 9\n"
// exit = 0
//
// The same item position, expanding to an associated type as well as a method.
// An `impl`'s item list is not a list of functions alone, and an expansion has to
// land in it whole: the `type` the arm writes answers the trait's `Item`, so the
// impl is complete and `<S as HasItem>::Item` names a type the block never wrote
// out.
// ---
trait HasItem {
    type Item;
    fn get(&self) -> i64;
}

struct S {
    v: i64,
}

macro_rules! parts {
    () => {
        type Item = i64;
        fn get(&self) -> i64 { self.v }
    };
}

impl HasItem for S {
    parts!();
}

fn main() {
    let s = S { v: 9 };
    let x: <S as HasItem>::Item = s.get();
    println!("{} {}", s.get(), x);
}
