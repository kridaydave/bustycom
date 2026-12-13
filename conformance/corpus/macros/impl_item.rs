// kind = "pass"
// stdout = "1 2 3 3\n"
// exit = 0
//
// A `macro_rules!` invoked at item position inside an `impl` block. The methods
// the arm writes are the block's methods, in the namespace a written method is
// in: the written `sum` calls two of them through `self`, `main` calls them from
// outside, and the second invocation stands after a written method — a block's
// items are a set, so where the expansion stood decides nothing about what it
// names.
// ---
struct Counter;

macro_rules! fields {
    ($($name:ident = $value:expr),* $(,)?) => {
        $(fn $name(&self) -> i64 { $value })*
    };
}

impl Counter {
    fn sum(&self) -> i64 {
        self.a() + self.b()
    }
    fields!(a = 1, b = 2,);
    fn third(&self) -> i64 {
        self.c()
    }
    fields!(c = 3);
}

fn main() {
    let counter = Counter;
    println!("{} {} {} {}", counter.a(), counter.b(), counter.third(), counter.sum());
}
