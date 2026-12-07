// A bound the declaration writes is an obligation on the impl header too: an
// `impl<T>` for a type that needs `T: Show` has to declare it, which is rustc's
// E0277 at the header rather than at some later use.
trait Show { fn show(&self) -> i64; }
struct Count { v: i64 }
impl Show for Count { fn show(&self) -> i64 { self.v } }
struct S<T: Show> { v: T }
impl<T> Show for S<T> { fn show(&self) -> i64 { 1 } }
fn main() { let s: S<Count> = S { v: Count { v: 7 } }; println!("{}", s.show()); }
