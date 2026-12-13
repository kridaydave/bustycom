// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
//
// The same picking rule without return types in play: two impls of one trait at two
// argument lists, and each call resolved by the argument it writes. Before the
// receiver was skipped, no candidate ever matched and every such call was refused
// by name.
trait Push<T> {
    fn push_one(&mut self, value: T);
}

struct S {
    n: i64,
}

impl Push<u8> for S {
    fn push_one(&mut self, value: u8) {
        self.n = self.n + value as i64;
    }
}

impl Push<i64> for S {
    fn push_one(&mut self, value: i64) {
        self.n = self.n + value;
    }
}

fn main() {
    let mut s = S { n: 0 };
    let byte: u8 = 2;
    s.push_one(byte);
    s.push_one(5i64);
    println!("{}", s.n);
}
