// A function whose return type is a reference to a type parameter is the same
// shape as any other function returning a reference: a lifetime-annotated program,
// refused by name rather than left to reach a caller as an unresolved reference.
struct Wrap<T> { v: T }
fn id_ref<T>(x: &T) -> &T { x }
fn main() { let w: Wrap<i64> = Wrap { v: 1 }; println!("{}", id_ref(&w).v); }
