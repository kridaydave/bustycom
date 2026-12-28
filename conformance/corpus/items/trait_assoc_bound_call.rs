// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// A trait associated function called through a type parameter bound
// (`T: Tr` calling `Tr::make(..)`) dispatches through that bound.
trait Tr {
    fn make<D>(d: D) -> Self;
}
struct D;
impl Tr for u8 {
    fn make<D>(_d: D) -> u8 {
        3
    }
}
fn f<T: Tr>(d: D) -> T {
    let x = Tr::make(d);
    x
}
fn main() {
    let x: u8 = f(D);
    println!("{}", x);
}
