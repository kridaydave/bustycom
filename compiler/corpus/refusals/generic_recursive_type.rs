// A generic type that contains itself with no indirection has no size, whatever
// its parameters are: rustc's E0072, at the instantiation this build lays out.
struct N<T> { next: N<T> }
fn main() { println!("{}", 1); }
