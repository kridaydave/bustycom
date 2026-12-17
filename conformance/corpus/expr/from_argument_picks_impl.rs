// kind = "pass"
// stdout = "101\n202\n202\n"
// exit = 0
// ---
// Two `From` impls for one type: the written argument picks the one rustc picks,
// and core's reflexive `impl<T> From<T> for T` is not it.
struct A(u32);
struct B(u32);
struct S(u32);

impl From<A> for S {
    fn from(a: A) -> S { S(a.0 + 100) }
}

impl From<B> for S {
    fn from(b: B) -> S { S(b.0 + 200) }
}

fn make_a() -> A { A(1) }

fn main() {
    println!("{}", S::from(make_a()).0);
    println!("{}", S::from(B(2)).0);
    let b = B(2);
    println!("{}", S::from(b).0);
}
