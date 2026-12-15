// kind = "error"
// code = "E0308"
//
// `S::get(s)` for `fn get(&self)`: the path form takes the receiver **as written**,
// so rustc does no autoref here and a `S` where a `&S` is wanted is `E0308`. A
// checker that peeled the argument and let the method's autoref rebuild the
// reference compiles this and prints 3, which is a program rustc rejects.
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
    println!("{}", S::get(s));
}
