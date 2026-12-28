// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// a macro repetition that declares one same-named nested item per method keeps
// each item scoped to its own method body
// ---
trait D {
    fn f() -> u8;
}

macro_rules! body {
    ($n:expr) => {
        fn f() -> u8 {
            struct V {
                m: u8,
            }
            let v = V { m: $n };
            v.m
        }
    };
}

macro_rules! impls {
    ($($name:ident => $n:expr)+) => {
        $(
            impl D for $name {
                body!($n);
            }
        )+
    };
}

struct A;
struct B;
impls! { A => 1 B => 2 }

fn main() {
    println!("{}", A::f() + B::f());
}
