// kind = "error"
// code = "E0615"
//
// `s.get` where `get` is a method: a method is not a field, so rustc refuses the
// read with E0615 and points at the parentheses that make it a call. A build
// that answered "no field `get` on type `S`" would describe a type that has the
// name as one that never did — the method's address is written `S::get`.
// ---
struct S {
    n: i64,
}

impl S {
    fn get(&self) -> i64 {
        self.n
    }
}

fn main() {
    let s = S { n: 3 };
    let f = s.get;
    println!("{}", f(&s));
}
