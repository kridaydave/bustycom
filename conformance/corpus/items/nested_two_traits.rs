// kind = "pass"
// stdout = "11 22\n"
// exit = 0
//
// Two bodies may each declare `trait T` beside a struct of their own, and each
// `impl T for …` means the trait next to it: the method `m` one body calls is the
// one that body declared, never the other's.
// ---
fn f() -> i64 {
    trait T {
        fn m(&self) -> i64;
    }
    struct A {
        v: i64,
    }
    impl T for A {
        fn m(&self) -> i64 {
            self.v + 1
        }
    }
    A { v: 10 }.m()
}

fn g() -> i64 {
    trait T {
        fn m(&self) -> i64;
    }
    struct B {
        v: i64,
    }
    impl T for B {
        fn m(&self) -> i64 {
            self.v + 2
        }
    }
    B { v: 20 }.m()
}

fn main() {
    println!("{} {}", f(), g());
}
