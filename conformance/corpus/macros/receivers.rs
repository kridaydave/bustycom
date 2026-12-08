// kind = "pass"
// stdout = "207\n"
// exit = 0
//
// names the transcriber binds are used as a method receiver, as a field read's
// base and as a field's value: all three are uses of the binding and are
// renamed, while the struct-literal label the value fills is not
// ---
struct P { n: i64 }
impl P {
    fn get(&self) -> i64 { self.n }
}
macro_rules! read_n {
    ($v:expr) => {{ let p = $v; p.get() + p.n }};
}
macro_rules! fill {
    ($v:expr) => {{ let n = $v; P { n: n }.n }};
}
fn main() {
    let p = P { n: 3 };
    println!("{}", read_n!(P { n: 100 }) + fill!(4) + p.n);
}
