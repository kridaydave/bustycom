// kind = "pass"
// stdout = "1\n2\n10\n20\n"
// exit = 0
//
// Two blocks may each declare `fn helper`, and two may each declare `struct
// Point`: rustc gives a block's items the block's scope, so neither name is the
// other's duplicate. Hoisting both into the module made the second `helper` an
// `E0428` on a crate rustc accepts.
// ---
fn a() -> i64 {
    fn helper() -> i64 {
        1
    }
    helper()
}

fn b() -> i64 {
    fn helper() -> i64 {
        2
    }
    helper()
}

fn c() -> i64 {
    struct Point {
        v: i64,
    }
    let p = Point { v: 10 };
    p.v
}

fn d() -> i64 {
    struct Point {
        v: i64,
    }
    let p = Point { v: 20 };
    p.v
}

fn main() {
    println!("{}", a());
    println!("{}", b());
    println!("{}", c());
    println!("{}", d());
}
