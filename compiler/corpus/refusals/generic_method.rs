// A method with parameters of its own is a different instantiation space from the
// impl's: the parameters this build instantiates are the impl's, so a method that
// adds one is refused by name.
struct Wrap<T> { v: T }
impl<T> Wrap<T> { fn map<U>(&self, f: U) -> i64 { 1 } }
fn main() { let w: Wrap<i64> = Wrap { v: 1 }; println!("{}", w.map(2)); }
