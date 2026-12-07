// A blanket impl of a trait on a generic type and a concrete impl of the same
// trait for an instantiation that satisfies the blanket's bound describe the same
// type: rustc's E0119, and it is coherence's question, not dispatch's.
trait Show { fn show(&self) -> i64; }
struct A { v: i64 }
impl Show for A { fn show(&self) -> i64 { self.v } }
struct Wrap<T> { inner: T }
impl<T: Show> Show for Wrap<T> { fn show(&self) -> i64 { 1 } }
impl Show for Wrap<A> { fn show(&self) -> i64 { 2 } }
fn main() { let a = Wrap { inner: A { v: 3 } }; println!("{}", a.show()); }
