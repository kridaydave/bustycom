// kind = "error"
// code = "E0624"
//
// A method is not public because its type is: `secret` is reachable only from
// the module that declares it, and calling it from outside is `E0624`.
// ---
mod a {
    pub struct S {
        pub n: i32,
    }

    impl S {
        fn secret(&self) -> i32 {
            8
        }
    }
}

fn main() {
    let s = a::S { n: 1 };
    println!("{}", s.secret());
}
