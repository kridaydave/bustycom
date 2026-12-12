// kind = "pass"
// stdout = "1 8\n"
// exit = 0
//
// A path inside a nested item starts where the body was written, not one module
// deeper: `super::top()` in a function of `mod m` is the crate root's `top` (1),
// not `m`'s (2), and two modules down it is `m::deep` (8).
// ---
fn top() -> i64 {
    1
}

mod m {
    pub fn top() -> i64 {
        2
    }

    pub fn f() -> i64 {
        fn inner() -> i64 {
            super::top()
        }
        inner()
    }

    fn deep() -> i64 {
        8
    }

    pub mod b {
        pub fn g() -> i64 {
            fn inner() -> i64 {
                super::deep()
            }
            inner()
        }
    }
}

fn main() {
    println!("{} {}", m::f(), m::b::g());
}
