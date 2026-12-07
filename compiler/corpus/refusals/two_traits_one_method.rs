// Two traits that both declare `go` and are both implemented for one type: the
// call does not name which one, so it is rustc's E0034, not the first impl found.
trait A { fn go(&self) -> i64; }
trait B { fn go(&self) -> i64; }
struct S { v: i64 }
impl A for S { fn go(&self) -> i64 { 1 } }
impl B for S { fn go(&self) -> i64 { 2 } }
fn main() { let s: S = S { v: 0 }; println!("{}", s.go()); }
