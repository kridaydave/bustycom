// kind = "error"
// code = "E0034"
//
// Two traits that both declare one method and are both implemented for one type:
// the call names no single item.
// ---
trait A {
    fn go(&self) -> i64;
}

trait B {
    fn go(&self) -> i64;
}

struct S {
    v: i64,
}

impl A for S {
    fn go(&self) -> i64 {
        1
    }
}

impl B for S {
    fn go(&self) -> i64 {
        2
    }
}

fn main() {
    let s: S = S { v: 0 };
    println!("{}", s.go());
}
