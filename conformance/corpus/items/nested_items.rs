// kind = "pass"
// stdout = "1\n44\n"
// exit = 0
//
// The other items a body may declare: a nested `fn`, a nested struct with
// an `impl` written beside it in the same body, and an enum in an inner
// block read by the block that declares it.
// ---
fn blocky() -> i64 {
    struct Point {
        v: i64,
    }
    impl Point {
        fn doubled(&self) -> i64 {
            self.v * 2
        }
    }
    fn add_one(n: i64) -> i64 {
        n + 1
    }
    let p = Point { v: add_one(20) };
    let r = {
        enum Small {
            A,
            B,
        }
        let s = Small::B;
        match s {
            Small::A => 1,
            Small::B => 2,
        }
    };
    p.doubled() + r
}

fn main() {
    fn inner() -> i32 {
        1
    }
    println!("{}", inner());
    println!("{}", blocky());
}
