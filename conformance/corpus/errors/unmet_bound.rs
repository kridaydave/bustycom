// kind = "error"
// code = "E0277"
//
// A call whose argument does not satisfy the function's bound: rustc's E0277,
// the code a build system classifies on.
// ---
trait Show {
    fn show(self) -> i64;
}

struct A {
    n: i64,
}

impl Show for A {
    fn show(self) -> i64 {
        self.n
    }
}

fn once<T: Show>(x: T) -> i64 {
    x.show()
}

fn main() {
    println!("{}", once(3));
}
