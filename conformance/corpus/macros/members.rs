// kind = "pass"
// stdout = "10\n"
// exit = 0
//
// a transcriber whose `let` names coincide with a field and a method the same
// expansion reads: only the bindings are renamed, so `s.x` and `s.go()` still
// resolve
// ---
struct S { x: i64 }
impl S {
    fn go(&self) -> i64 { self.x }
}
macro_rules! read {
    ($s:expr) => {{ let x = $s.x; let go = $s.go(); x + go }};
}
fn main() {
    let s = S { x: 5 };
    println!("{}", read!(s));
}
